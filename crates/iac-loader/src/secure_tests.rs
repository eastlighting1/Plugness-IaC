use super::*;

#[cfg(windows)]
#[test]
fn yf_ldr_10_windows_containment_uses_native_ordinal_case_comparison() {
    use std::ffi::OsStr;
    assert!(same_component(OsStr::new("Project"), OsStr::new("PROJECT")));
    // Unicode lowercase folding would conflate Kelvin sign with Latin K.
    assert!(!same_component(OsStr::new("K"), OsStr::new("K")));
    assert!(!same_component(OsStr::new("İ"), OsStr::new("i\u{307}")));
    assert!(!same_component(OsStr::new("ß"), OsStr::new("SS")));
    assert!(!within(Path::new("C:/K/file.yaml"), Path::new("C:/K")));
    assert!(!same_path(
        Path::new("C:/K/file.yaml"),
        Path::new("C:/K/file.yaml")
    ));
}
use std::{
    io::Read,
    sync::atomic::{AtomicU64, Ordering},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/secure-tests")
            .join(format!(
                "secure-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn directory_link(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let target = native_path(target);
        let link = native_path(link);
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "junction: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    #[cfg(target_os = "linux")]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn yf_ldr_09_12_portable_lexical_paths() {
    assert_eq!(validate_path("extra/").unwrap(), "extra");
    assert!(validate_path(&"é".repeat(240)).is_ok());
    assert!(validate_path(&"é".repeat(241)).is_err());
    for path in [
        "",
        "/x",
        "C:/x",
        "a\\b",
        "a//b",
        ".",
        "a/../b",
        "a/./b",
        "a\0b",
        "x?",
        "a/*",
        "nul.yaml",
        "foo/COM1.txt",
        "Lpt9",
        "a.",
        "a ",
        "a//",
    ] {
        assert_eq!(
            validate_path(path).unwrap_err().code,
            "PLG-1007",
            "{path:?}"
        );
    }
    for path in ["../x", "a/../../x"] {
        assert_eq!(validate_path(path).unwrap_err().code, "PLG-1002");
    }
    assert_eq!(validate_path("${HOME}/x").unwrap_err().code, "PLG-3107");
}

#[test]
fn yf_ldr_10_11_regular_reads_and_handle_directory_listing() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("project")).unwrap();
    let project = fixture.0.join("project");
    fs::write(project.join("z.yaml"), "z: 1").unwrap();
    fs::write(project.join("a.yaml"), "a: 2").unwrap();
    let secure = SecureRoot::new(&project).unwrap();
    let mut text = String::new();
    secure
        .open("a.yaml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "a: 2");
    assert_eq!(secure.list("").unwrap(), ["a.yaml", "z.yaml"]);
    assert!(!secure.is_dir("a.yaml").unwrap());
}

#[test]
fn yf_ldr_10_13_inside_outside_and_ancestor_links() {
    let fixture = Fixture::new();
    let project = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir_all(project.join("data")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(project.join("data/a.yaml"), "safe: yes").unwrap();
    fs::write(outside.join("a.yaml"), "outside: yes").unwrap();
    directory_link(&project.join("data"), &project.join("inside"));
    directory_link(&outside, &project.join("outside"));
    directory_link(&project, &project.join("loop"));
    let secure = SecureRoot::new(&project).unwrap();
    assert!(secure.open("inside/a.yaml").is_ok());
    assert!(secure.is_dir("inside").unwrap());
    assert_eq!(secure.open("outside/a.yaml").unwrap_err().code, "PLG-1006");
    let cycle = secure.resolve("loop/a.yaml").unwrap_err();
    assert_eq!(cycle.code, "PLG-1003");
    assert!(cycle.message.contains("->"));
}

#[test]
fn yf_ldr_11_swap_between_resolution_and_open_is_rejected() {
    let fixture = Fixture::new();
    let project = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir_all(project.join("data")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(project.join("data/a.yaml"), "inside").unwrap();
    fs::write(outside.join("a.yaml"), "outside").unwrap();
    let secure = SecureRoot::new(&project).unwrap();
    let error = secure
        .open_after_check("data/a.yaml", |_| {
            fs::rename(project.join("data"), project.join("old-data")).unwrap();
            directory_link(&outside, &project.join("data"));
        })
        .unwrap_err();
    assert_eq!(error.code, "PLG-1006");
}

#[cfg(target_os = "linux")]
#[test]
fn yf_ldr_10_13_link_hop_limit_and_nonancestor_cycle() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("target.yaml"), "safe: yes").unwrap();
    for n in (0..41).rev() {
        let target = if n == 40 {
            "target.yaml".into()
        } else {
            format!("link{}", n + 1)
        };
        std::os::unix::fs::symlink(target, fixture.0.join(format!("link{n}"))).unwrap();
    }
    let secure = SecureRoot::new(&fixture.0).unwrap();
    assert!(secure.open("link1").is_ok());
    assert_eq!(secure.open("link0").unwrap_err().code, "PLG-1003");
    std::os::unix::fs::symlink("b", fixture.0.join("a")).unwrap();
    std::os::unix::fs::symlink("a", fixture.0.join("b")).unwrap();
    assert_eq!(secure.open("a").unwrap_err().code, "PLG-1003");
    // Parent segments in a link target are interpreted after preceding links,
    // never lexically collapsed before the link component is resolved.
    fs::create_dir_all(fixture.0.join("branch/deep")).unwrap();
    fs::write(fixture.0.join("branch/expected.yaml"), "correct").unwrap();
    fs::write(fixture.0.join("expected.yaml"), "wrong").unwrap();
    std::os::unix::fs::symlink("branch/deep", fixture.0.join("pivot")).unwrap();
    std::os::unix::fs::symlink("pivot/../expected.yaml", fixture.0.join("alias")).unwrap();
    let mut content = String::new();
    secure
        .open("alias")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert_eq!(content, "correct");
}
