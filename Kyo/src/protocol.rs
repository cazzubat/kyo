//! Kyo's first Hub operation. Wire primitives come from the pinned upstream.
use libipc_rust::wire::{ByteString, DecodeError, Decoder, Encoder, Utf8String, decode_message_header};

pub fn endpoint_magic(name: &str) -> u32 {
    let mut hash = 0_u32;
    for byte in name.bytes() {
        hash = hash.wrapping_add(u32::from(byte));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

pub fn initialize_request() -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.encode(&endpoint_magic("HubServer")).unwrap();
    encoder.encode(&1_i32).unwrap();
    encoder.finish().0
}

#[derive(Debug)]
pub struct InitialStatePrefix {
    pub settings_json: Vec<u8>,
    pub config_directory: Vec<u8>,
    pub data_directory: Vec<u8>,
    pub persists_sessions: bool,
    pub uses_sql_database: bool,
    pub user_agent: String,
}

/// Decode only the documented prefix; this is a diagnostic, not a full Hub client.
pub fn initial_state_prefix(bytes: &[u8]) -> Result<InitialStatePrefix, DecodeError> {
    let mut decoder = Decoder::new(bytes, []);
    if decode_message_header(&mut decoder)? != (endpoint_magic("HubServer"), 2) {
        return Err(DecodeError::InvalidValue("expected Hub InitializeResponse"));
    }
    let settings: ByteString = decoder.decode_with_max_size(4 * 1024 * 1024)?;
    let config: ByteString = decoder.decode_with_max_size(64 * 1024)?;
    let data: ByteString = decoder.decode_with_max_size(64 * 1024)?;
    Ok(InitialStatePrefix {
        settings_json: settings.0,
        config_directory: config.0,
        data_directory: data.0,
        persists_sessions: decoder.decode()?,
        uses_sql_database: decoder.decode()?,
        user_agent: decoder
            .decode_with_max_size::<Utf8String>(64 * 1024)?
            .into_string()
            .map_err(|_| DecodeError::InvalidUtf8)?,
    })
}

/// Encode Hub::UIInfo in the field order of the pinned HubClient.ipc.
/// The integration probe advertises only the capabilities it implements.
pub fn probe_ui_info() -> Vec<u8> {
    let mut e = Encoder::new();
    e.encode(&Option::<Utf8String>::None).unwrap(); // ui_font_family
    e.encode(&Option::<Utf8String>::None).unwrap(); // system_font_family
    e.encode(&1_i32).unwrap(); // PreferredColorScheme::Dark
    for _ in 0..6 {
        e.encode(&false).unwrap();
    } // PiP, location, translator, spellchecker
    e.encode(&Option::<i32>::None).unwrap(); // microphone authorization
    e.encode(&Option::<i32>::None).unwrap(); // geolocation authorization
    for capability in [false, false, true, true, true, false, false, false, true, false] {
        e.encode(&capability).unwrap();
    }
    e.encode(&vec![Utf8String::from("pt-BR")]).unwrap();
    e.encode(&Option::<u64>::None).unwrap(); // presentation_gpu_device
    e.encode(&Vec::<u64>::new()).unwrap(); // DRM modifiers
    e.finish().0
}

/// IDs are read from the pinned definitions so synchronous response slots are retained.
pub fn message_id(endpoint: &str, name: &str) -> Option<i32> {
    let source = match endpoint {
        "HubServer" => include_str!("../../Services/Hub/HubServer.ipc"),
        "HubClient" => include_str!("../../Services/Hub/HubClient.ipc"),
        _ => return None,
    };
    let body = source.split(&format!("endpoint {endpoint}")).nth(1)?;
    let mut id = 1;
    for line in body.lines().map(str::trim) {
        if line.starts_with("//") || !(line.contains("=|") || line.contains("=>")) {
            continue;
        }
        let declaration = line.rsplit(']').next()?;
        if declaration.split('(').next()?.trim() == name {
            return Some(id);
        }
        id += if line.contains("=>") { 2 } else { 1 };
    }
    None
}

pub fn hub_request(name: &str) -> Encoder {
    let mut e = Encoder::new();
    e.encode(&endpoint_magic("HubServer")).unwrap();
    e.encode(&message_id("HubServer", name).expect("known pinned Hub message"))
        .unwrap();
    e
}

pub fn create_view_request() -> Vec<u8> {
    let mut e = hub_request("create_view");
    e.encode(&0_u8).unwrap(); // regular browsing session
    e.encode(&1.0_f64).unwrap();
    e.encode(&60.0_f64).unwrap();
    e.encode(&Option::<u64>::None).unwrap(); // display
    e.encode(&false).unwrap(); // HDR
    e.encode(&false).unwrap(); // no system theme override
    e.encode(&Option::<u64>::None).unwrap(); // no screen rects
    e.encode(&Option::<u64>::None).unwrap(); // no owner view
    e.encode(&true).unwrap(); // dark websites
    e.encode(&true).unwrap(); // tab
    e.finish().0
}

#[cfg(test)]
mod tests {
    use super::*;
    use libipc_rust::transport::Transport;

    #[test]
    fn handshake_crosses_real_upstream_transport() {
        let (client, handle) = Transport::create_paired().unwrap();
        let server = Transport::from_handle(handle).unwrap();
        client.post_message(initialize_request(), vec![]).unwrap();
        client.flush();
        let request = server.receive().unwrap();
        let mut decoder = Decoder::new(request.bytes(), []);
        assert_eq!(
            decode_message_header(&mut decoder).unwrap(),
            (endpoint_magic("HubServer"), 1)
        );
        assert_eq!(decoder.remaining_bytes(), 0);
        let mut response = Encoder::new();
        response.encode(&endpoint_magic("HubServer")).unwrap();
        response.encode(&2_i32).unwrap();
        for text in [b"{}".as_slice(), b"/tmp/config", b"/tmp/data"] {
            response.encode(&ByteString(text.to_vec())).unwrap();
        }
        response.encode(&true).unwrap();
        response.encode(&true).unwrap();
        response.encode(&Utf8String::from("Ladybird")).unwrap();
        server.post_message(response.finish().0, vec![]).unwrap();
        server.flush();
        let received = client.receive().unwrap();
        let state = initial_state_prefix(received.bytes()).unwrap();
        assert_eq!(state.settings_json, b"{}");
        assert_eq!(state.user_agent, "Ladybird");
        client.close();
        server.close();
    }

    #[test]
    fn initialize_matches_upstream_generated_endpoint() {
        let definition = include_str!("../../Services/Hub/HubServer.ipc");
        let endpoint = definition.split("endpoint HubServer").nth(1).unwrap();
        let first_message = endpoint
            .lines()
            .map(str::trim)
            .find(|line| line.contains("=>"))
            .unwrap();
        assert_eq!(first_message, "initialize() => (Hub::InitialState state)");
        // Fixture calculated by the original Meta/Utils/utils.py string_hash.
        assert_eq!(endpoint_magic("HubServer"), 622382276);
    }

    #[test]
    fn rejects_wrong_endpoint_and_truncated_response() {
        assert!(initial_state_prefix(&initialize_request()).is_err());
        for length in 0..8 {
            assert!(initial_state_prefix(&initialize_request()[..length]).is_err());
        }
    }
}
