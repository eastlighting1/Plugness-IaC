fn main() -> std::io::Result<()> {
    let mut server = iac_protocol::Server::new()?;
    iac_protocol::serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        &mut server,
    )
}
