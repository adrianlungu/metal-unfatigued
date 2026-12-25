//! Addresses of people to look for games at, besides the local network.
pub type Ip = [u8; 4];

/// People played with before, one address a line, the latest first.
pub const FILE_NAME: &str = "metal-unfatigued-players.txt";
const MOST: usize = 16;

/// Whether an address can be another player's.
pub fn is_player(ip: Ip) -> bool {
    !matches!(ip, [0 | 127 | 224..=255, ..])
}

/// The addresses in a text, separated by anything. Everything else is skipped.
pub fn parse(text: &str) -> Vec<Ip> {
    let mut found = Vec::new();
    for word in text.split(|c: char| !c.is_ascii_digit() && c != '.') {
        if let Ok(ip) = word.parse::<std::net::Ipv4Addr>() {
            let ip = ip.octets();
            if is_player(ip) && !found.contains(&ip) && found.len() < MOST {
                found.push(ip);
            }
        }
    }
    found
}

pub fn list(players: &[Ip], separator: &str) -> String {
    let names: Vec<_> = players
        .iter()
        .map(|&ip| std::net::Ipv4Addr::from(ip).to_string())
        .collect();
    names.join(separator)
}

/// Put a player first. Returns whether that changed who is remembered.
pub fn remember(players: &mut Vec<Ip>, ip: Ip) -> bool {
    if !is_player(ip) || players.contains(&ip) {
        return false;
    }
    players.insert(0, ip);
    players.truncate(MOST);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_addresses_in_any_list() {
        let expected = vec![[192, 168, 1, 20], [100, 64, 0, 5]];
        for text in [
            "192.168.1.20, 100.64.0.5",
            "192.168.1.20 100.64.0.5",
            "192.168.1.20\r\n100.64.0.5\r\n192.168.1.20\r\n",
            "Bob 192.168.1.20; 300.1.1.1; 1.2.3; 100.64.0.5; 127.0.0.1; 255.255.255.255",
        ] {
            assert_eq!(parse(text), expected, "{text}");
        }
        assert_eq!(parse(&list(&expected, ", ")), expected);
        assert!(parse("").is_empty());
    }

    #[test]
    fn remembers_the_latest_first() {
        let mut players = Vec::new();
        for i in 1..=20 {
            assert!(remember(&mut players, [10, 0, 0, i]));
        }
        assert!(!remember(&mut players, [10, 0, 0, 20]));
        assert!(!remember(&mut players, [127, 0, 0, 1]));
        assert_eq!((players.len(), players[0]), (MOST, [10, 0, 0, 20]));
    }
}
