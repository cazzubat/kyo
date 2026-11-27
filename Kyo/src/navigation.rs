//! Resolve local address input before it crosses the strict engine IPC decoder.
pub fn resolve(input: &str) -> Result<String, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Digite um endereço ou uma busca.");
    }
    let explicit = ["https:", "http:", "file:", "about:"]
        .iter()
        .any(|scheme| input.starts_with(scheme));
    let candidate = if explicit {
        input.to_owned()
    } else if input.contains('.') && !input.chars().any(char::is_whitespace) {
        format!("https://{input}")
    } else {
        let mut search = url::Url::parse("https://duckduckgo.com/").map_err(|_| "Buscador inválido.")?;
        search.query_pairs_mut().append_pair("q", input);
        return Ok(search.into());
    };
    let parsed = url::Url::parse(&candidate).map_err(|_| "Endereço inválido. Confira o domínio e tente novamente.")?;
    if matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_none() {
        return Err("O endereço precisa de um domínio.");
    }
    Ok(parsed.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonicalizes_addresses_and_encodes_queries_locally() {
        assert_eq!(resolve("example.com").unwrap(), "https://example.com/");
        assert_eq!(resolve("https://example.com").unwrap(), "https://example.com/");
        assert_eq!(resolve("about:blank").unwrap(), "about:blank");
        let search = url::Url::parse(&resolve("café Rust & Linux").unwrap()).unwrap();
        assert_eq!(search.query_pairs().next().unwrap().1, "café Rust & Linux");
    }
    #[test]
    fn refuses_empty_or_malformed_addresses_before_ipc() {
        assert!(resolve(" ").is_err());
        assert!(resolve("https://://example.com").is_err());
        assert!(resolve("https://[invalid").is_err());
    }
}
