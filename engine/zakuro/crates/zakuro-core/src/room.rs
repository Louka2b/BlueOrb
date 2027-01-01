//! rooms, where consoles on different computers meet for local wireless
//! a room is a server every member keeps a TCP connection to, it hands out MACs and passes what one sends to its target or everyone else
//! what goes thru is the members' business, the room never peeks

// BLUEORB_COOP_ROOM_V1
// BLUEORB_COOP_ROOM_V2
// BLUEORB_COOP_ROOM_V3
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub type Mac = [u8; 6];
/// every member of the room
pub const BROADCAST: Mac = [0xFF; 6];
/// the port a room listens on unless told otherwise
pub const DEFAULT_PORT: u16 = 24873;
/// rooms and members on another version don't meet
const VERSION: u32 = 3;
/// biggest message, a beacon or packet w/ room to spare
const LARGEST: usize = 64 * 1024;
/// how long joining waits for the room to answer
const PATIENCE: Duration = Duration::from_secs(5);

/// someone in a room and the game they play
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerPresence {
    pub zone_id: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub speed: f32,
    pub avatar_style: u8,
    pub in_battle: bool,
    /// what the game has the player doing (order, direction, tile, map)
    pub steps: (u16, u16, [i16; 2], u16),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemotePlayer {
    pub mac: Mac,
    pub nickname: String,
    pub presence: PlayerPresence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyMonSummary {
    pub level: u8,
    pub hp: u16,
    pub max_hp: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoopEvent {
    ZoneWarp { zone_id: u16, x: f32, y: f32, z: f32, yaw: f32 },
    BattleStart { zone_id: u16, is_trainer: bool },
    BattleEnd,
    CutsceneState(bool),
    PartySync { party_count: u8, mons: Vec<PartyMonSummary> },
    /// two players in the same battle
    Fight(crate::combate::FightMessage),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub nickname: String,
    pub mac: Mac,
    pub game: String,
}

#[derive(Serialize, Deserialize)]
enum ToRoom {
    Hello { version: u32, nickname: String, password: String },
    /// the game the member plays now, none when nothing
    Playing(String),
    Packet { to: Mac, body: Vec<u8> },
    Presence(PlayerPresence),
    SetLeader(Mac),
    Coop(CoopEvent),
}

#[derive(Serialize, Deserialize)]
enum FromRoom {
    Welcome { mac: Mac, name: String },
    Refused(String),
    Members(Vec<Member>),
    Packet { from: Mac, body: Vec<u8> },
    PresenceUpdate(RemotePlayer),
    PresenceLeft(Mac),
    Leader(Option<Mac>),
    Coop { from: Mac, event: CoopEvent },
}

fn write<T: Serialize>(stream: &mut impl Write, message: &T) -> std::io::Result<()> {
    let body = postcard::to_allocvec(message).map_err(std::io::Error::other)?;
    let mut framed = Vec::with_capacity(4 + body.len());
    framed.extend_from_slice(&(body.len() as u32).to_le_bytes());
    framed.extend_from_slice(&body);
    stream.write_all(&framed)
}

fn read<T: DeserializeOwned>(stream: &mut impl Read) -> std::io::Result<T> {
    let mut length = [0u8; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > LARGEST {
        return Err(std::io::Error::other("a message too large for a room"));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    postcard::from_bytes(&body).map_err(std::io::Error::other)
}

/// a room this program holds open for others
pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    seats: Arc<Mutex<Seats>>,
}

struct Seats {
    name: String,
    password: String,
    most: usize,
    /// the members and the stream each is written thru
    taken: Vec<(Member, Arc<Mutex<TcpStream>>)>,
    /// last part of the next MAC handed out
    next: u32,
    presences: HashMap<Mac, PlayerPresence>,
    leader: Option<Mac>,
}

impl Seats {
    fn members(&self) -> Vec<Member> {
        self.taken.iter().map(|(member, _)| member.clone()).collect()
    }

    /// tells everyone who's in the room
    fn announce(&self) {
        let members = FromRoom::Members(self.members());
        for (_, stream) in &self.taken {
            if let Ok(mut stream) = stream.lock() {
                let _ = write(&mut *stream, &members);
            }
        }
    }
}

impl Server {
    /// opens a room on port (0 for any free one) for up to most members
    pub fn start(port: u16, name: &str, password: &str, most: usize) -> std::io::Result<Server> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let seats = Arc::new(Mutex::new(Seats {
            name: name.to_owned(),
            password: password.to_owned(),
            most: most.max(2),
            taken: Vec::new(),
            next: 1,
            presences: HashMap::new(),
            leader: None,
        }));
        let (stopping, room) = (stop.clone(), seats.clone());
        std::thread::Builder::new().name("room".into()).spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, address)) => {
                        let (stopping, room) = (stopping.clone(), room.clone());
                        let _ = std::thread::Builder::new()
                            .name("room member".into())
                            .spawn(move || seat(stream, address.to_string(), &room, &stopping));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
                    Err(error) => {
                        log::warn!("the room stopped taking members, {error}");
                        break;
                    }
                }
            }
        })?;
        log::info!("room {name} open on port {port}");
        Ok(Server { port, stop, seats })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn members(&self) -> Vec<Member> {
        self.seats.lock().map(|seats| seats.members()).unwrap_or_default()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(seats) = self.seats.lock() {
            for (_, stream) in &seats.taken {
                if let Ok(stream) = stream.lock() {
                    let _ = stream.shutdown(Shutdown::Both);
                }
            }
        }
    }
}

/// a member's stay in the room, hello to leaving
fn seat(mut stream: TcpStream, address: String, seats: &Mutex<Seats>, stop: &AtomicBool) {
    // on windows a stream inherits the listener's nonblocking, the member would vanish at the first read w/ nothing to read yet
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(PATIENCE));
    let Ok(ToRoom::Hello { version, nickname, password }) = read(&mut stream) else { return };
    let _ = stream.set_read_timeout(None);
    let Ok(writer) = stream.try_clone() else { return };
    let writer = Arc::new(Mutex::new(writer));
    let mac = {
        let Ok(mut room) = seats.lock() else { return };
        let refusal = if version != VERSION {
            Some("the room is for another version of Zakuro".to_owned())
        } else if !room.password.is_empty() && password != room.password {
            Some("the password is wrong".to_owned())
        } else if room.taken.len() >= room.most {
            Some("the room is full".to_owned())
        } else if room.taken.iter().any(|(member, _)| member.nickname == nickname) {
            Some("someone in the room has that nickname".to_owned())
        } else {
            None
        };
        if let Some(reason) = refusal {
            let _ = write(&mut stream, &FromRoom::Refused(reason));
            return;
        }
        // locally administered addrs, Z and K, then the member's number
        let number = room.next;
        room.next += 1;
        let mac = [0x02, 0x5A, 0x4B, (number >> 16) as u8, (number >> 8) as u8, number as u8];
        let welcome = FromRoom::Welcome { mac, name: room.name.clone() };
        if write(&mut stream, &welcome).is_err() {
            return;
        }
        let existing_presences: Vec<FromRoom> = room
            .taken
            .iter()
            .filter_map(|(m, _)| {
                room.presences.get(&m.mac).map(|p| FromRoom::PresenceUpdate(RemotePlayer {
                    mac: m.mac,
                    nickname: m.nickname.clone(),
                    presence: p.clone(),
                }))
            })
            .collect();
        for pmsg in existing_presences {
            let _ = write(&mut stream, &pmsg);
        }
        let leader_changed = if room.leader.is_none() {
            room.leader = Some(mac);
            true
        } else {
            false
        };
        let _ = write(&mut stream, &FromRoom::Leader(room.leader));
        room.taken.push((Member { nickname: nickname.clone(), mac, game: String::new() }, writer));
        if leader_changed {
            let lmsg = FromRoom::Leader(room.leader);
            for (_, s) in &room.taken {
                if let Ok(mut s) = s.lock() {
                    let _ = write(&mut *s, &lmsg);
                }
            }
        }
        room.announce();
        mac
    };
    log::info!("{nickname} joined the room from {address}");
    while !stop.load(Ordering::Relaxed) {
        let Ok(message) = read::<ToRoom>(&mut stream) else { break };
        let Ok(mut room) = seats.lock() else { break };
        match message {
            ToRoom::Packet { to, body } => {
                let packet = FromRoom::Packet { from: mac, body };
                for (member, stream) in &room.taken {
                    if member.mac != mac && (to == BROADCAST || member.mac == to) {
                        if let Ok(mut stream) = stream.lock() {
                            let _ = write(&mut *stream, &packet);
                        }
                    }
                }
            }
            ToRoom::Playing(game) => {
                if let Some((member, _)) = room.taken.iter_mut().find(|(member, _)| member.mac == mac) {
                    member.game = game;
                }
                room.announce();
            }
            ToRoom::Presence(presence) => {
                room.presences.insert(mac, presence.clone());
                let sender_nick = room
                    .taken
                    .iter()
                    .find(|(m, _)| m.mac == mac)
                    .map(|(m, _)| m.nickname.clone())
                    .unwrap_or_default();
                let update = FromRoom::PresenceUpdate(RemotePlayer {
                    mac,
                    nickname: sender_nick,
                    presence,
                });
                for (member, stream) in &room.taken {
                    if member.mac != mac {
                        if let Ok(mut stream) = stream.lock() {
                            let _ = write(&mut *stream, &update);
                        }
                    }
                }
            }
            ToRoom::SetLeader(target) => {
                if room.leader == Some(mac) && room.taken.iter().any(|(m, _)| m.mac == target) {
                    room.leader = Some(target);
                    let lmsg = FromRoom::Leader(room.leader);
                    for (_, stream) in &room.taken {
                        if let Ok(mut stream) = stream.lock() {
                            let _ = write(&mut *stream, &lmsg);
                        }
                    }
                }
            }
            ToRoom::Coop(event) => {
                let cmsg = FromRoom::Coop { from: mac, event };
                for (member, stream) in &room.taken {
                    if member.mac != mac {
                        if let Ok(mut stream) = stream.lock() {
                            let _ = write(&mut *stream, &cmsg);
                        }
                    }
                }
            }
            ToRoom::Hello { .. } => {}
        }
    }
    if let Ok(mut room) = seats.lock() {
        room.taken.retain(|(member, _)| member.mac != mac);
        room.presences.remove(&mac);
        if room.leader == Some(mac) {
            room.leader = room.taken.first().map(|(m, _)| m.mac);
            let lmsg = FromRoom::Leader(room.leader);
            for (_, stream) in &room.taken {
                if let Ok(mut stream) = stream.lock() {
                    let _ = write(&mut *stream, &lmsg);
                }
            }
        }
        let left_msg = FromRoom::PresenceLeft(mac);
        for (_, stream) in &room.taken {
            if let Ok(mut stream) = stream.lock() {
                let _ = write(&mut *stream, &left_msg);
            }
        }
        room.announce();
    }
    log::info!("{nickname} left the room");
}

/// what the room connection and the console's side share
struct Shared {
    mac: Mac,
    room: String,
    open: AtomicBool,
    members: Mutex<Vec<Member>>,
    /// what came for the console and from whom, oldest first
    inbox: Mutex<VecDeque<(Mac, Vec<u8>)>>,
    presences: Mutex<HashMap<Mac, (RemotePlayer, std::time::Instant)>>,
    leader: Mutex<Option<Mac>>,
    coop_events: Mutex<VecDeque<(Mac, CoopEvent)>>,
}

/// this program in a room
pub struct Connection {
    stream: TcpStream,
    outbox: Sender<ToRoom>,
    shared: Arc<Shared>,
}

impl Connection {
    /// joins the room at address (`host:port`) as nickname
    pub fn join(address: &str, nickname: &str, password: &str) -> Result<Connection, String> {
        let target = address
            .to_socket_addrs()
            .map_err(|error| format!("{address} is not an address, {error}"))?
            .next()
            .ok_or_else(|| format!("{address} is not an address"))?;
        let mut stream = TcpStream::connect_timeout(&target, PATIENCE).map_err(|error| format!("could not reach {address}, {error}"))?;
        let _ = stream.set_nodelay(true);
        let hello = ToRoom::Hello { version: VERSION, nickname: nickname.to_owned(), password: password.to_owned() };
        write(&mut stream, &hello).map_err(|error| format!("could not greet the room, {error}"))?;
        stream.set_read_timeout(Some(PATIENCE)).map_err(|error| error.to_string())?;
        let (mac, room) = match read::<FromRoom>(&mut stream) {
            Ok(FromRoom::Welcome { mac, name }) => (mac, name),
            Ok(FromRoom::Refused(reason)) => return Err(format!("the room turned you away, {reason}")),
            Ok(_) => return Err("the room answered something else".into()),
            Err(error) => return Err(format!("the room did not answer, {error}")),
        };
        stream.set_read_timeout(None).map_err(|error| error.to_string())?;
        let shared = Arc::new(Shared {
            mac,
            room,
            open: AtomicBool::new(true),
            members: Mutex::new(Vec::new()),
            inbox: Mutex::new(VecDeque::new()),
            presences: Mutex::new(HashMap::new()),
            leader: Mutex::new(None),
            coop_events: Mutex::new(VecDeque::new()),
        });

        // this side's sends go thru their own thread, the console never waits on the network
        let (outbox, outgoing) = channel::<ToRoom>();
        let mut writer = stream.try_clone().map_err(|error| error.to_string())?;
        let sending = shared.clone();
        std::thread::Builder::new()
            .name("room sending".into())
            .spawn(move || {
                for message in outgoing {
                    if write(&mut writer, &message).is_err() {
                        sending.open.store(false, Ordering::Relaxed);
                        break;
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        let mut reader = stream.try_clone().map_err(|error| error.to_string())?;
        let receiving = shared.clone();
        std::thread::Builder::new()
            .name("room receiving".into())
            .spawn(move || {
                while let Ok(message) = read::<FromRoom>(&mut reader) {
                    match message {
                        FromRoom::Members(members) => {
                            if let Ok(mut known) = receiving.members.lock() {
                                *known = members;
                            }
                        }
                        FromRoom::Packet { from, body } => {
                            if let Ok(mut inbox) = receiving.inbox.lock() {
                                // a console that stopped taking them doesn't pile them up forever
                                if inbox.len() >= 4096 {
                                    inbox.pop_front();
                                }
                                inbox.push_back((from, body));
                            }
                        }
                        FromRoom::PresenceUpdate(rp) => {
                            if let Ok(mut map) = receiving.presences.lock() {
                                map.insert(rp.mac, (rp, std::time::Instant::now()));
                            }
                        }
                        FromRoom::PresenceLeft(mac) => {
                            if let Ok(mut map) = receiving.presences.lock() {
                                map.remove(&mac);
                            }
                        }
                        FromRoom::Leader(leader_mac) => {
                            if let Ok(mut l) = receiving.leader.lock() {
                                *l = leader_mac;
                            }
                        }
                        FromRoom::Coop { from, event } => {
                            if let Ok(mut q) = receiving.coop_events.lock() {
                                if q.len() >= 256 {
                                    q.pop_front();
                                }
                                q.push_back((from, event));
                            }
                        }
                        FromRoom::Welcome { .. } | FromRoom::Refused(_) => {}
                    }
                }
                receiving.open.store(false, Ordering::Relaxed);
                log::info!("left the room");
            })
            .map_err(|error| error.to_string())?;
        log::info!("joined the room {} as {nickname}", shared.room);
        Ok(Connection { stream, outbox, shared })
    }

    /// the room's name
    pub fn room(&self) -> &str {
        &self.shared.room
    }

    pub fn mac(&self) -> Mac {
        self.shared.mac
    }

    pub fn open(&self) -> bool {
        self.shared.open.load(Ordering::Relaxed)
    }

    pub fn members(&self) -> Vec<Member> {
        self.shared.members.lock().map(|members| members.clone()).unwrap_or_default()
    }

    /// tells the room what game this member plays, none for none
    pub fn playing(&self, game: &str) {
        let _ = self.outbox.send(ToRoom::Playing(game.to_owned()));
    }

    pub fn send_presence(&self, presence: PlayerPresence) {
        let _ = self.outbox.send(ToRoom::Presence(presence));
    }

    pub fn remote_players(&self) -> Vec<RemotePlayer> {
        let Ok(mut map) = self.shared.presences.lock() else {
            return Vec::new();
        };
        map.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(6));
        map.values().map(|(rp, _)| rp.clone()).collect()
    }

    pub fn leader(&self) -> Option<Mac> {
        self.shared.leader.lock().ok().and_then(|l| *l)
    }

    pub fn is_leader(&self) -> bool {
        self.leader() == Some(self.shared.mac)
    }

    pub fn set_leader(&self, mac: Mac) {
        let _ = self.outbox.send(ToRoom::SetLeader(mac));
    }

    pub fn send_coop(&self, event: CoopEvent) {
        let _ = self.outbox.send(ToRoom::Coop(event));
    }

    pub fn drain_coop(&self) -> Vec<(Mac, CoopEvent)> {
        self.shared
            .coop_events
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// the console's way into the room, leaves what came b4 it
    pub fn link(&self) -> Link {
        if let Ok(mut inbox) = self.shared.inbox.lock() {
            inbox.clear();
        }
        Link { outbox: self.outbox.clone(), shared: self.shared.clone() }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shared.open.store(false, Ordering::Relaxed);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// what the console sends into a room and takes out of it
#[derive(Clone)]
pub struct Link {
    outbox: Sender<ToRoom>,
    shared: Arc<Shared>,
}

impl Link {
    pub fn mac(&self) -> Mac {
        self.shared.mac
    }

    /// is the room still there
    pub fn open(&self) -> bool {
        self.shared.open.load(Ordering::Relaxed)
    }

    /// sends body to the member at the addr, or everyone
    pub fn send(&self, to: Mac, body: Vec<u8>) {
        let _ = self.outbox.send(ToRoom::Packet { to, body });
    }

    /// what came since the last call and from whom
    pub fn receive(&self) -> Vec<(Mac, Vec<u8>)> {
        self.shared.inbox.lock().map(|mut inbox| inbox.drain(..).collect()).unwrap_or_default()
    }

    /// a link w/ no room behind it, hands sends to the other end of the pair, for two consoles in one program
    pub fn pair() -> (Link, Link) {
        let make = |mac: Mac| {
            Arc::new(Shared {
                mac,
                room: "pair".into(),
                open: AtomicBool::new(true),
                members: Mutex::new(Vec::new()),
                inbox: Mutex::new(VecDeque::new()),
                presences: Mutex::new(HashMap::new()),
                leader: Mutex::new(None),
                coop_events: Mutex::new(VecDeque::new()),
            })
        };
        let (first, second) = (make([0x02, 0x5A, 0x4B, 0, 0, 1]), make([0x02, 0x5A, 0x4B, 0, 0, 2]));
        let carry = |from: Arc<Shared>, to: Arc<Shared>| {
            let (outbox, outgoing) = channel::<ToRoom>();
            std::thread::spawn(move || {
                for message in outgoing {
                    if let ToRoom::Packet { to: address, body } = message {
                        if address == BROADCAST || address == to.mac {
                            if let Ok(mut inbox) = to.inbox.lock() {
                                inbox.push_back((from.mac, body));
                            }
                        }
                    }
                }
            });
            outbox
        };
        let first_link = Link { outbox: carry(first.clone(), second.clone()), shared: first.clone() };
        let second_link = Link { outbox: carry(second.clone(), first.clone()), shared: second };
        (first_link, second_link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// two room members get their own addrs, see each other, and what one sends (direct or to everyone) reaches only the other
    #[test]
    fn a_room_passes_packets_between_members() {
        let server = Server::start(0, "test", "", 4).unwrap();
        let address = format!("127.0.0.1:{}", server.port());
        let first = Connection::join(&address, "first", "").unwrap();
        let second = Connection::join(&address, "second", "").unwrap();
        assert_ne!(first.mac(), second.mac());
        assert!(Connection::join(&address, "first", "").is_err(), "a nickname taken");

        let (to_first, to_second) = (first.link(), second.link());
        to_first.send(second.mac(), b"hello".to_vec());
        to_second.send(BROADCAST, b"all".to_vec());
        let wait = |link: &Link| {
            for _ in 0..200 {
                let got = link.receive();
                if !got.is_empty() {
                    return got;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Vec::new()
        };
        assert_eq!(wait(&to_second), vec![(first.mac(), b"hello".to_vec())]);
        assert_eq!(wait(&to_first), vec![(second.mac(), b"all".to_vec())]);
        for _ in 0..200 {
            if first.members().len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(first.members().len(), 2);
        drop(second);
        for _ in 0..200 {
            if first.members().len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(server.members().len(), 1);
    }

    #[test]
    fn a_room_syncs_overworld_presences() {
        let server = Server::start(0, "coop", "", 4).unwrap();
        let address = format!("127.0.0.1:{}", server.port());
        let alice = Connection::join(&address, "Alice", "").unwrap();
        let bob = Connection::join(&address, "Bob", "").unwrap();

        alice.send_presence(PlayerPresence {
            zone_id: 102,
            x: 150.0,
            y: 0.0,
            z: -240.0,
            yaw: 1.5,
            speed: 1.0,
            avatar_style: 3,
            steps: Default::default(),
            in_battle: false,
        });
        let mut seen = Vec::new();
        for _ in 0..200 {
            seen = bob.remote_players();
            if !seen.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].nickname, "Alice");
        assert_eq!(seen[0].presence.zone_id, 102);
        assert!(alice.remote_players().is_empty());
    }

    #[test]
    fn a_room_tracks_leader_and_routes_coop_events() {
        let server = Server::start(0, "coop2", "", 4).unwrap();
        let address = format!("127.0.0.1:{}", server.port());
        let alice = Connection::join(&address, "Alice", "").unwrap();
        let bob = Connection::join(&address, "Bob", "").unwrap();

        for _ in 0..200 {
            if alice.is_leader() && bob.leader() == Some(alice.mac()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(alice.is_leader());
        assert!(!bob.is_leader());

        alice.send_coop(CoopEvent::ZoneWarp { zone_id: 42, x: 10.0, y: 0.0, z: -20.0, yaw: 0.5 });
        let mut evs = Vec::new();
        for _ in 0..200 {
            evs = bob.drain_coop();
            if !evs.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(evs.len(), 1);
        assert!(matches!(evs[0].1, CoopEvent::ZoneWarp { zone_id: 42, .. }));

        alice.send_coop(CoopEvent::CutsceneState(true));
        let mut cut_evs = Vec::new();
        for _ in 0..200 {
            cut_evs = bob.drain_coop();
            if !cut_evs.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(cut_evs.len(), 1);
        assert!(matches!(cut_evs[0].1, CoopEvent::CutsceneState(true)));

        alice.set_leader(bob.mac());
        for _ in 0..200 {
            if bob.is_leader() && !alice.is_leader() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(bob.is_leader());

        drop(bob);
        for _ in 0..200 {
            if alice.is_leader() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(alice.is_leader());
    }
}
