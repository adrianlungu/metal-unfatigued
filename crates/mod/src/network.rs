//! Multiplayer while a VPN is connected.
//!
//! DirectPlay announces a game to 255.255.255.255. The system sends that over
//! the default route, and a VPN's tunnel refuses it. DirectPlay then reports an
//! unknown error, and the game closes. Here such a message goes to the
//! broadcast address of each local network instead, and never fails.
//!
//! The question for games also goes straight to the players in the settings and
//! to everyone played with before, wherever they are. Their games then appear
//! in the game's list without anyone typing an address.
//!
//! During a match the game also waits less before it sends, see [`quicken`].
use crate::game::{self, Game};
use crate::win32::*;
use crate::{glide, log};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use unfatigued_core::players::{self, Ip};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Address {
    family: u16,
    /// Big-endian, as sent.
    port: u16,
    ip: [u8; 4],
    zero: [u8; 8],
}

/// `INTERFACE_INFO`: each address has room for IPv6.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Interface {
    flags: u32,
    address: Address,
    more1: [u8; 8],
    broadcast: Address,
    more2: [u8; 8],
    mask: Address,
    more3: [u8; 8],
}
const _: () = assert!(core::mem::size_of::<Interface>() == 76);

const AF_INET: u16 = 2;
const SIO_GET_INTERFACE_LIST: u32 = 0x4004_747f;
const UP: u32 = 1;
const LOOPBACK: u32 = 4;
const POINT_TO_POINT: u32 = 8;

/// Where DirectPlay asks for games, big-endian.
const ASK_FOR_GAMES: u16 = 47624u16.to_be();

type Connect = unsafe extern "system" fn(usize, *const Address, i32) -> i32;
type SendTo = unsafe extern "system" fn(usize, *const u8, i32, i32, *const Address, i32) -> i32;
type Ioctl = unsafe extern "system" fn(
    usize,
    u32,
    *const u8,
    u32,
    *mut Interface,
    u32,
    *mut u32,
    usize,
    usize,
) -> i32;

static SEND_TO: AtomicUsize = AtomicUsize::new(0);
static IOCTL: AtomicUsize = AtomicUsize::new(0);
static CONNECT: AtomicUsize = AtomicUsize::new(0);
static PLAYED_WITH: Mutex<Vec<Ip>> = Mutex::new(Vec::new());

/// Seconds between two packets to the other players. Each has the orders given
/// since the last, so this delays every order.
const SEND_EVERY: (usize, f32, f32) = (0xd_23c4, 0.24, 0.1);
/// Seconds without an answer until a packet is sent again.
const REPEAT_AFTER: (usize, f32, f32) = (0xd_23c8, 1.5, 0.5);
/// How often that happens before the player is dropped: `cmp [esi+0x24], imm8`
/// in two places. Three times as often, so that it still takes 7.5 seconds.
const REPEATS: [usize; 2] = [0x39c4, 0x3a90];
const REPEATS_CODE: [u8; 3] = [0x83, 0x7e, 0x24];
const REPEATS_COUNT: (u8, u8) = (5, 15);

/// Make multiplayer react faster. Only the sender decides on these, so a player
/// without the mod can take part.
pub unsafe fn quicken(game: Game) {
    let floats = [SEND_EVERY, REPEAT_AFTER];
    let known = floats.iter().all(|&(at, original, ours)| {
        let now = game::read::<f32>(game.exe + at);
        now == original || now == ours
    }) && REPEATS.iter().all(|&at| {
        let [a, b, c, count] = game::read::<[u8; 4]>(game.exe + at);
        [a, b, c] == REPEATS_CODE && (count == REPEATS_COUNT.0 || count == REPEATS_COUNT.1)
    });
    if !known {
        log::write("network: unexpected code in the game, its timing is left as it is");
        return;
    }
    if cfg!(feature = "original-pace") {
        return;
    }
    for (at, _, ours) in floats {
        game::patch(game.exe + at, ours);
    }
    for at in REPEATS {
        game::patch(game.exe + at + REPEATS_CODE.len(), REPEATS_COUNT.1);
    }
}

/// For testing: whether this packet gets lost. Counts what is sent in a match.
fn lost(to: &Address) -> bool {
    use std::sync::atomic::AtomicU32;
    static SENT: AtomicU32 = AtomicU32::new(0);
    if !cfg!(feature = "lose-packets") || to.ip == [255; 4] || to.port == ASK_FOR_GAMES {
        return false;
    }
    let sent = SENT.fetch_add(1, Relaxed) + 1;
    if sent.is_multiple_of(100) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let seconds = now.map_or(0.0, |now| now.as_secs_f64());
        log::write(&format!("network: {sent} packets at {seconds:.1}"));
    }
    sent.is_multiple_of(10)
}

/// The broadcast address of a network, unless it has none.
fn broadcast(interface: &Interface) -> Option<[u8; 4]> {
    let (ip, mask) = (interface.address.ip, interface.mask.ip);
    let host_bits = u32::from_be_bytes(mask).count_zeros();
    (interface.flags & (UP | LOOPBACK | POINT_TO_POINT) == UP && host_bits >= 2 && ip != [0; 4])
        .then(|| core::array::from_fn(|i| ip[i] | !mask[i]))
}

/// DirectPlay connects to everyone in a game.
unsafe extern "system" fn connect(socket: usize, to: *const Address, length: i32) -> i32 {
    const WOULD_BLOCK: u32 = 10035;
    let original: Connect = core::mem::transmute(CONNECT.load(Relaxed));
    let result = original(socket, to, length);
    let error = GetLastError();
    if (result == 0 || error == WOULD_BLOCK) && length >= 16 && (*to).family == AF_INET {
        if let Ok(mut played_with) = PLAYED_WITH.lock() {
            if players::remember(&mut played_with, (*to).ip) {
                let _ = std::fs::write(players::FILE_NAME, players::list(&played_with, "\r\n"));
            }
        }
    }
    SetLastError(error);
    result
}

unsafe extern "system" fn send_to(
    socket: usize,
    data: *const u8,
    length: i32,
    flags: i32,
    to: *const Address,
    to_length: i32,
) -> i32 {
    if !to.is_null() && to_length >= 16 && lost(&*to) {
        return length;
    }
    let sent = send_to_network(socket, data, length, flags, to, to_length);
    if to.is_null() || to_length < 16 || (*to).ip != [255; 4] || (*to).port != ASK_FOR_GAMES {
        return sent;
    }
    let mut ask = glide::settings().players.clone();
    if let Ok(played_with) = PLAYED_WITH.lock() {
        ask.extend(
            played_with
                .iter()
                .filter(|ip| !glide::settings().players.contains(ip)),
        );
    }
    let original: SendTo = core::mem::transmute(SEND_TO.load(Relaxed));
    let error = GetLastError();
    for &ip in &ask {
        let to = Address { ip, ..*to };
        original(socket, data, length, flags, &to, 16);
    }
    SetLastError(error);
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !ask.is_empty() && !LOGGED.swap(true, Relaxed) {
        log::write(&format!(
            "network: also asked {} for games",
            players::list(&ask, ", ")
        ));
    }
    sent
}

unsafe fn send_to_network(
    socket: usize,
    data: *const u8,
    length: i32,
    flags: i32,
    to: *const Address,
    to_length: i32,
) -> i32 {
    let original: SendTo = core::mem::transmute(SEND_TO.load(Relaxed));
    let refused = cfg!(feature = "refuse-broadcasts") && !to.is_null() && (*to).ip == [255; 4];
    let sent = if refused {
        -1
    } else {
        original(socket, data, length, flags, to, to_length)
    };
    if sent >= 0 || to.is_null() || to_length < 16 {
        return sent;
    }
    let mut to = *to;
    if to.family != AF_INET || to.ip != [255; 4] {
        return sent;
    }
    let ioctl: Ioctl = core::mem::transmute(IOCTL.load(Relaxed));
    let mut found = [Interface::default(); 32];
    let mut bytes = 0;
    ioctl(
        socket,
        SIO_GET_INTERFACE_LIST,
        core::ptr::null(),
        0,
        found.as_mut_ptr(),
        core::mem::size_of_val(&found) as u32,
        &mut bytes,
        0,
        0,
    );
    let count = (bytes as usize / core::mem::size_of::<Interface>()).min(found.len());
    let mut reached = Vec::new();
    for ip in found[..count].iter().filter_map(broadcast) {
        to.ip = ip;
        if original(socket, data, length, flags, &to, 16) >= 0 {
            reached.push(ip);
        }
    }
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Relaxed) {
        log::write(&format!(
            "network: a broadcast failed, sent to {reached:?} instead"
        ));
    }
    length
}

/// Load DirectPlay's network part early and take over how it sends. DirectPlay
/// gets this same copy when it loads the library itself.
pub unsafe fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = LoadLibraryA(c"dpwsockx.dll".as_ptr());
        if provider == 0 {
            log::write("network: DirectPlay is not installed");
            return;
        }
        IOCTL.store(game::address_of(c"ws2_32.dll", c"WSAIoctl"), Relaxed);
        let mut replaced = 0;
        for library in [c"wsock32.dll", c"ws2_32.dll"] {
            let target = game::address_of(library, c"sendto");
            if target != 0 && IOCTL.load(Relaxed) != 0 {
                SEND_TO.store(target, Relaxed);
                replaced = game::replace_import(provider, target, send_to as *const () as usize);
                if replaced != 0 {
                    let known = std::fs::read_to_string(players::FILE_NAME).unwrap_or_default();
                    if let Ok(mut played_with) = PLAYED_WITH.lock() {
                        *played_with = players::parse(&known);
                    }
                    let target = game::address_of(library, c"connect");
                    CONNECT.store(target, Relaxed);
                    if target != 0 {
                        game::replace_import(provider, target, connect as *const () as usize);
                    }
                    break;
                }
            }
        }
        log::write(match replaced {
            0 => "network: this DirectPlay is not supported, left as it is",
            _ => "network: broadcasts work around a VPN",
        });
    });
}
