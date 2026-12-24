#![allow(dead_code)]
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

pub struct Fake {
    child: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
    next: u64,
}

impl Fake {
    pub fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gd-ref-fake"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn fake sidecar");
        let stdin = child.stdin.take().expect("stdin");
        let reader = BufReader::new(child.stdout.take().expect("stdout"));
        let mut fake = Self {
            child,
            stdin,
            reader,
            next: 0,
        };
        let hello = fake.read();
        assert_eq!(hello["v"], "gd-ref.v1");
        assert_eq!(hello["event"], "hello");
        fake
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).unwrap();
        assert!(n > 0, "sidecar closed stdout unexpectedly");
        serde_json::from_str(line.trim()).unwrap()
    }

    fn send(&mut self, op: &str, args: Value) -> Value {
        self.next += 1;
        let req = json!({"v": "gd-ref.v1", "id": self.next, "op": op, "args": args});
        writeln!(self.stdin, "{}", serde_json::to_string(&req).unwrap()).unwrap();
        self.stdin.flush().unwrap();
        self.read()
    }

    pub fn call(&mut self, op: &str, args: Value) -> Value {
        let resp = self.send(op, args);
        assert_eq!(resp["v"], "gd-ref.v1");
        assert_eq!(resp["ok"], true, "{op} {resp}");
        resp["result"].clone()
    }

    pub fn fail(&mut self, op: &str, args: Value) -> Value {
        let resp = self.send(op, args);
        assert_eq!(resp["ok"], false, "{op} {resp}");
        resp["error"].clone()
    }

    pub fn stop(mut self) {
        let bye = self.call("shutdown", json!({}));
        assert_eq!(bye["bye"], true);
        drop(self.stdin);
        assert!(self.child.wait().unwrap().success());
    }
}

pub fn helper_error(result: &Value, code: &str, needle: &str) {
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["code"], code, "{result}");
    assert!(
        result["error"].as_str().unwrap().contains(needle),
        "{result}"
    );
}
