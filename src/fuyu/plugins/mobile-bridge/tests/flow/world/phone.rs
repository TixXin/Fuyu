use fuyu_system_machine::crypto::{derive, lock, public_of, shared, unlock};
use mobile_bridge::pairing::{check_code, commit};
use mobile_bridge::wire::{b64, encode_json, frame_iv, sha256, unb64};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Phone {
    pub id: String,
    pub name: String,
    secret: Vec<u8>,
    greetings: u8,
    once: Vec<u8>,
    nonce: Vec<u8>,
    hello_key: Vec<u8>,
    desktop: Vec<u8>,
    up: Vec<u8>,
    down: Vec<u8>,
    sent: u64,
    heard: Option<u64>,
    asked: i64,
    pub link: u64,
    pub shared: bool,
}

pub enum With<'a> {
    Nothing,
    Token(&'a str),
    Ask(&'a str),
    OldAsk,
}

impl Phone {
    pub fn new(id: &str, name: &str) -> Phone {
        Phone {
            id: id.to_owned(),
            name: name.to_owned(),
            secret: format!("secret of {id}").into_bytes(),
            greetings: 0,
            once: Vec::new(),
            nonce: Vec::new(),
            hello_key: Vec::new(),
            desktop: Vec::new(),
            up: Vec::new(),
            down: Vec::new(),
            sent: 0,
            heard: None,
            asked: 0,
            link: 0,
            shared: false,
        }
    }

    pub fn other_key(mut self) -> Phone {
        self.secret.push(b'!');
        self
    }

    pub fn twin(&self) -> Phone {
        let mut twin = self.clone();
        twin.greetings += 100;
        twin
    }

    pub fn public(&self) -> String {
        b64(&public_of(&self.secret))
    }

    pub fn join(&self, room: &str) -> Value {
        json!({ "type": "join", "roomId": room, "deviceId": self.id, "role": "mobile" })
    }

    pub fn hello(&mut self, desktop: &str, with: With, now: u64) -> Value {
        self.greetings += 1;
        self.sent = 0;
        self.heard = None;
        self.desktop = unb64(desktop).unwrap();
        self.once = [self.id.as_bytes(), &[self.greetings]].concat();
        self.nonce = sha256(&format!("{} {}", self.public(), self.greetings))[..16].to_vec();
        let once = public_of(&self.once);
        self.hello_key = derive(&shared(&once, &self.desktop), &[], "fuyu-mobile/v1 hello", 0);
        let aad = encode_json(&json!({ "v": 1, "k": "hello", "e": b64(&once), "d": self.id }));
        let mut body = json!({ "name": self.name, "pub": self.public(), "n": b64(&self.nonce), "ts": now });
        match with {
            With::Nothing => {}
            With::Token(token) => body["token"] = json!(token),
            With::Ask(promise) => {
                body["req"] = json!(2);
                body["pc"] = json!(promise);
            }
            With::OldAsk => body["req"] = json!(1),
        }
        let iv = [self.greetings; 12];
        let data = lock(&self.hello_key, &iv, &format!("fuyu-mobile/1|hello|{aad}"), body.to_string().as_bytes());
        self.address(json!({ "type": "cipher", "alg": "ecdh-p256-aes256gcm", "iv": b64(&iv), "data": b64(&data), "aad": aad }))
    }

    fn address(&self, mut frame: Value) -> Value {
        if self.shared {
            frame["from"] = json!(self.id);
        }
        frame
    }

    pub fn welcomed(&mut self, frame: &Value) -> Result<Value, String> {
        let aad = frame["aad"].as_str().unwrap();
        let header: Value = serde_json::from_slice(&unb64(aad).unwrap()).unwrap();
        let bytes = |value: &Value| unb64(value.as_str().unwrap()).unwrap();
        if header["k"] == "denied" {
            let plain = unlock(&self.hello_key, &bytes(&frame["iv"]), &format!("fuyu-mobile/1|denied|{aad}"), &bytes(&frame["data"]));
            let denied: Value = serde_json::from_slice(&plain.expect("a refusal is sealed")).unwrap();
            return Err(denied["reason"].as_str().unwrap().to_owned());
        }
        let desktop_once = bytes(&header["e"]);
        let once = public_of(&self.once);
        let material = [
            shared(&once, &desktop_once),
            shared(&once, &self.desktop),
            shared(&public_of(&self.secret), &desktop_once),
        ];
        let salt = [self.nonce.clone(), bytes(&header["n"])].concat();
        self.up = derive(&material.concat(), &salt, "fuyu-mobile/v1 session", 0);
        self.down = derive(&material.concat(), &salt, "fuyu-mobile/v1 session", 1);
        Ok(self.read(frame))
    }

    pub fn read(&mut self, frame: &Value) -> Value {
        let seq = frame["seq"].as_u64().unwrap();
        assert!(self.heard.is_none_or(|heard| seq == heard + 1), "frame {seq} after {:?}", self.heard);
        self.heard = Some(seq);
        let iv = frame_iv(2, seq);
        assert_eq!(frame["iv"], b64(&iv));
        assert_eq!(frame.get("to").is_some(), self.shared || frame.get("aad").is_some());
        let bound = format!("fuyu-mobile/1|2|{seq}|{}", frame["aad"].as_str().unwrap_or_default());
        let plain = unlock(&self.down, &iv, &bound, &unb64(frame["data"].as_str().unwrap()).unwrap());
        serde_json::from_slice(&plain.expect("a frame sealed for this phone")).unwrap()
    }

    pub fn frame(&mut self, said: &Value) -> Value {
        let seq = self.sent;
        self.sent += 1;
        let iv = frame_iv(1, seq);
        let data = lock(&self.up, &iv, &format!("fuyu-mobile/1|1|{seq}|"), said.to_string().as_bytes());
        self.address(json!({ "type": "cipher", "alg": "aes-256-gcm", "seq": seq, "iv": b64(&iv), "data": b64(&data) }))
    }

    pub fn request(&mut self, method: &str, params: Value) -> (i64, Value) {
        self.asked += 1;
        (self.asked, self.frame(&json!({ "t": "req", "id": self.asked, "m": method, "p": params })))
    }

    pub fn promise(&self, nonce: &str) -> String {
        commit("phone", &self.public(), nonce)
    }

    pub fn code(&self, own: &str, desktop: &str) -> String {
        check_code(&b64(&self.desktop), &self.public(), own, desktop)
    }
}
