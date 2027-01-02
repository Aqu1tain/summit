use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);
const OPENING_TIMEOUT: Duration = Duration::from_secs(30);
/// Long enough for a large map to open.
const ASKS_AGAIN: Duration = Duration::from_secs(8);

/// Talks to the server Everest opens when its debug mode is on.
#[derive(Clone, Copy)]
pub struct Remote {
    port: u16,
}

/// Where the player is, in pixels from the corner of the room.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Session {
    pub area: String,
    pub room: String,
    pub x: f32,
    pub y: f32,
}

impl Default for Remote {
    fn default() -> Self {
        Self { port: 32270 }
    }
}

impl Remote {
    pub fn new(port: u16) -> Self {
        Self { port }
    }

    pub fn is_up(&self) -> bool {
        self.connect().is_ok()
    }

    fn connect(&self) -> io::Result<TcpStream> {
        let connect = |ip: IpAddr| {
            TcpStream::connect_timeout(&(ip, self.port).into(), Duration::from_millis(500))
        };
        // Everest listens on "localhost", which is IPv6 only on macOS.
        connect(Ipv4Addr::LOCALHOST.into()).or_else(|_| connect(Ipv6Addr::LOCALHOST.into()))
    }

    pub fn get(&self, path: &str) -> io::Result<String> {
        let mut stream = self.connect()?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        let port = self.port;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes())?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response)?;
        parse_response(&String::from_utf8_lossy(&response))
    }

    /// Loads the last version of the map and puts the player in it.
    pub fn play(&self, area: &str, room: &str, position: Option<(f32, f32)>) -> io::Result<()> {
        let area = encode(area);
        self.get(&format!("/reloadmap?area={area}&side=A"))?;
        if self.session()?.is_none() {
            self.open(&area, ASKS_AGAIN)?;
        }
        let at = position.map(|(x, y)| format!("&x={x}&y={y}")).unwrap_or_default();
        let room = encode(room);
        self.get(&format!("/tp?area={area}&side=A&level={room}{at}&forcenew=true"))?;
        let _ = self.get("/focus");
        Ok(())
    }

    /// Teleporting from the menu can crash Everest, which then creates the save
    /// while the game reads it. Its console does it safely, but what it opens is lost when
    /// the title screen comes up at the same time.
    fn open(&self, area: &str, again: Duration) -> io::Result<()> {
        let load = format!("/console?command=load%20{area}");
        self.get(&load)?;
        let mut asked = Instant::now();
        let deadline = Instant::now() + OPENING_TIMEOUT;
        while self.session()?.is_none() {
            if Instant::now() > deadline {
                return Err(io::Error::other("Celeste did not open the map, see its log.txt"));
            }
            if asked.elapsed() > again {
                self.get(&load)?;
                asked = Instant::now();
            }
            thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    pub fn session(&self) -> io::Result<Option<Session>> {
        Ok(parse_session(&self.get("/session")?))
    }
}

fn parse_response(response: &str) -> io::Result<String> {
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((response, ""));
    let status = head.split(' ').nth(1).unwrap_or_default();
    let chunked = head.to_lowercase().contains("transfer-encoding: chunked");
    let body = if chunked { join_chunks(body) } else { body.to_string() };
    if status != "200" {
        let reason = body.trim().trim_start_matches("ERROR: ").to_string();
        return Err(io::Error::other(reason));
    }
    Ok(body)
}

fn join_chunks(body: &str) -> String {
    let mut joined = String::new();
    let mut rest = body;
    while let Some((size, tail)) = rest.split_once("\r\n") {
        let Ok(size) = usize::from_str_radix(size.trim(), 16) else { break };
        let Some(chunk) = tail.get(..size).filter(|chunk| !chunk.is_empty()) else { break };
        joined += chunk;
        rest = tail[size..].trim_start_matches("\r\n");
    }
    joined
}

fn parse_session(yaml: &str) -> Option<Session> {
    let value = |key: &str| {
        let line = yaml.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?;
        Some(line.trim().trim_matches(['"', '\'']).to_string())
    };
    let area = value("Area").filter(|area| !area.is_empty())?;
    Some(Session {
        area,
        room: value("Level")?,
        x: value("X")?.parse().ok()?,
        y: value("Y")?.parse().ok()?,
    })
}

fn encode(text: &str) -> String {
    let keep = |b: u8| b.is_ascii_alphanumeric() || b"-_./~".contains(&b);
    text.bytes()
        .map(|b| if keep(b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn finds_the_game_on_either_loopback_address() {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            let listener = TcpListener::bind(address).unwrap();
            let port = listener.local_addr().unwrap().port();
            assert!(Remote::new(port).is_up(), "{address}");
        }
    }

    #[test]
    fn reads_where_the_player_is() {
        let yaml = "Area: SummitPlaytest/a\nSide: A\nLevel: a-00\nMapBin: x\nX: 12.5\nY: -3\nTP: /tp\n";
        let session = parse_session(yaml).unwrap();
        assert_eq!((session.room.as_str(), session.x, session.y), ("a-00", 12.5, -3.0));
        assert!(parse_session("Area: \nSide: '?'\nLevel: \nX: 0\nY: 0\n").is_none());
    }

    #[test]
    fn errors_of_the_game_are_reported() {
        let response = "HTTP/1.1 400 Bad Request\r\nA: b\r\n\r\nERROR: Chapter not found: x";
        assert_eq!(parse_response(response).unwrap_err().to_string(), "Chapter not found: x");
    }

    #[test]
    fn chunked_answers_are_joined() {
        let response = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nOK\r\n1\r\n!\r\n0\r\n\r\n";
        assert_eq!(parse_response(response).unwrap(), "OK!");
    }

    /// Plays a map on a pretend game, and returns what was asked of it.
    fn requests_to_play(sessions: &'static [&'static str]) -> Vec<String> {
        let play = |remote: Remote| remote.play("Summit/my-map", "a 00", Some((8.0, 16.0)));
        requests(sessions, "/focus", play)
    }

    fn requests(
        sessions: &'static [&'static str],
        last: &'static str,
        ask: impl FnOnce(Remote) -> io::Result<()>,
    ) -> Vec<String> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut sessions = sessions.iter().copied();
        let server = thread::spawn(move || {
            let mut asked = Vec::new();
            while sessions.len() > 0 || asked.last().map(String::as_str) != Some(last) {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 512];
                let length = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap().to_string();
                let body = if path == "/session" { sessions.next().unwrap() } else { "OK" };
                write!(stream, "HTTP/1.1 200 OK\r\n\r\n{body}").unwrap();
                asked.push(path);
            }
            asked
        });
        ask(Remote::new(port)).unwrap();
        server.join().unwrap()
    }

    const MENU: &str = "Area: \nSide: '?'\nLevel: \nX: 0\nY: 0\n";
    const IN_LEVEL: &str = "Area: Summit/my-map\nSide: A\nLevel: b\nX: 0\nY: 0\n";
    const RELOAD: &str = "/reloadmap?area=Summit/my-map&side=A";
    const TELEPORT: &str = "/tp?area=Summit/my-map&side=A&level=a%2000&x=8&y=16&forcenew=true";

    #[test]
    fn playing_reloads_then_teleports() {
        assert_eq!(requests_to_play(&[IN_LEVEL]), [RELOAD, "/session", TELEPORT, "/focus"]);
    }

    #[test]
    fn a_map_that_does_not_open_is_asked_for_again() {
        let asked = requests(&[MENU, MENU, IN_LEVEL], "/session", |remote| remote.open("a", Duration::ZERO));
        let load = "/console?command=load%20a";
        assert_eq!(asked, [load, "/session", load, "/session", load, "/session"]);
    }

    #[test]
    fn playing_from_the_menu_opens_the_map_before_teleporting() {
        let load = "/console?command=load%20Summit/my-map";
        assert_eq!(
            requests_to_play(&[MENU, MENU, IN_LEVEL]),
            [RELOAD, "/session", load, "/session", "/session", TELEPORT, "/focus"]
        );
    }
}
