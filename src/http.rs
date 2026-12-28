//! HTTPS through WinHTTP, which Windows already has loaded: no TLS library in the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// Nobody answered.
    Offline,
    Status(u32),
}

/// One host, with its connection kept open between requests.
pub struct Host {
    // Fields drop in order: the connection has to go before its session.
    conn: Handle,
    _session: Handle,
    /// The game and its client sign their own certificates. Only ever set for 127.0.0.1.
    local: bool,
    auth: Option<String>,
}

fn check(h: *mut c_void) -> std::result::Result<Handle, Fail> {
    if h.is_null() {
        Err(Fail::Offline)
    } else {
        Ok(Handle(h))
    }
}

impl Host {
    pub fn remote(name: &str) -> std::result::Result<Host, Fail> {
        Self::open(name, 443, false, None)
    }
    pub fn local(port: u16, password: Option<&str>) -> std::result::Result<Host, Fail> {
        let auth = password.map(|p| format!("Authorization: Basic {}\r\n", base64(format!("riot:{p}").as_bytes())));
        Self::open("127.0.0.1", port, true, auth)
    }
    /// Riot's own API. The key goes into a header, never into an address.
    pub fn riot(name: &str, key: &str) -> std::result::Result<Host, Fail> {
        Self::open(name, 443, false, Some(format!("X-Riot-Token: {key}\r\n")))
    }
    /// The relay of a group, which has the key.
    pub fn relay(name: &str, port: u16, code: &str) -> std::result::Result<Host, Fail> {
        Self::open(name, port, name == "127.0.0.1", Some(format!("X-AM-BUSH: {code}\r\n")))
    }
    /// A pretend Riot on this computer, for tests.
    pub fn riot_here(port: u16, key: &str) -> std::result::Result<Host, Fail> {
        Self::open("127.0.0.1", port, true, Some(format!("X-Riot-Token: {key}\r\n")))
    }
    fn open(name: &str, port: u16, local: bool, auth: Option<String>) -> std::result::Result<Host, Fail> {
        unsafe {
            let access = if local { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY };
            let session = check(WinHttpOpen(w!("Ambush.GG"), access, PCWSTR::null(), PCWSTR::null(), 0))?;
            let wait = if local { 4000 } else { 10000 };
            let _ = WinHttpSetTimeouts(session.0, wait, wait, wait, wait);
            let conn = check(WinHttpConnect(session.0, &HSTRING::from(name), port, 0))?;
            Ok(Host { conn, _session: session, local, auth })
        }
    }
    pub fn get(&self, path: &str) -> std::result::Result<Vec<u8>, Fail> {
        self.send(w!("GET"), path, &[])
    }
    pub fn post(&self, path: &str, body: &[u8]) -> std::result::Result<(), Fail> {
        self.send(w!("POST"), path, body).map(|_| ())
    }
    /// Like `post`, for those who want the answer.
    pub fn tell(&self, path: &str, body: &[u8]) -> std::result::Result<Vec<u8>, Fail> {
        self.send(w!("POST"), path, body)
    }
    pub fn delete(&self, path: &str) -> std::result::Result<(), Fail> {
        self.send(w!("DELETE"), path, &[]).map(|_| ())
    }
    fn send(&self, verb: PCWSTR, path: &str, body: &[u8]) -> std::result::Result<Vec<u8>, Fail> {
        unsafe {
            let req = check(WinHttpOpenRequest(self.conn.0, verb, &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            if self.local {
                let flags = SECURITY_FLAG_IGNORE_UNKNOWN_CA | SECURITY_FLAG_IGNORE_CERT_CN_INVALID | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID | SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE;
                WinHttpSetOption(Some(req.0), WINHTTP_OPTION_SECURITY_FLAGS, Some(&flags.to_le_bytes())).map_err(|_| Fail::Offline)?;
            }
            let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
            let head: Option<Vec<u16>> = Some(format!("{}{kind}", self.auth.as_deref().unwrap_or_default()).encode_utf16().collect()).filter(|h: &Vec<u16>| !h.is_empty());
            WinHttpSendRequest(req.0, head.as_deref(), (!body.is_empty()).then_some(body.as_ptr() as _), body.len() as u32, body.len() as u32, 0).map_err(|_| Fail::Offline)?;
            WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| Fail::Offline)?;
            let (mut code, mut len) = (0u32, 4u32);
            WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as _), &mut len, std::ptr::null_mut())
                .map_err(|_| Fail::Offline)?;
            let mut out = vec![];
            loop {
                let start = out.len();
                out.resize(start + 16 * 1024, 0);
                let mut got = 0;
                if WinHttpReadData(req.0, out[start..].as_mut_ptr() as _, 16 * 1024, &mut got).is_err() {
                    let _ = GetLastError();
                    return Err(Fail::Offline);
                }
                out.truncate(start + got as usize);
                if got == 0 {
                    break;
                }
                if out.len() > 64 << 20 {
                    return Err(Fail::Offline);
                }
            }
            if (200..=204).contains(&code) {
                Ok(out)
            } else {
                #[cfg(test)]
                println!("  said: {}", String::from_utf8_lossy(&out[..out.len().min(200)]));
                Err(Fail::Status(code))
            }
        }
    }
    pub fn json<T: serde::de::DeserializeOwned>(&self, path: &str) -> std::result::Result<T, Fail> {
        serde_json::from_slice(&self.get(path)?).map_err(|_| Fail::Status(0))
    }
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_pads() {
        assert_eq!(["", "f", "fo", "foo", "riot:x"].map(|s| base64(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "cmlvdDp4"]);
    }
    #[test]
    fn names_are_escaped() {
        assert_eq!(encode("Hide on bush"), "Hide%20on%20bush");
        assert_eq!(encode("é&#"), "%C3%A9%26%23");
    }
}
