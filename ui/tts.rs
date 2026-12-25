//! Text to speech (`voicechat/Tts.cpp`): the DLL speaks through Windows' SAPI, this port through
//! `espeak-ng` (or `espeak`), one process per utterance and one utterance at a time. Without either
//! program there is no speech engine: no voices, and `SpeakText` fails as the DLL's does.

use mlua::{Lua, Table};
use std::collections::VecDeque;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

struct Utterance {
    id: u32,
    dest: u8,
    voice: String,
    text: String,
    rate: i32,
    volume: i32,
}

#[derive(Default)]
struct Speech {
    queue: VecDeque<Utterance>,
    speaking: Option<(u32, u8, Child)>,
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Speech {
    fn stop(&mut self) {
        self.queue.clear();
        if let Some((_, _, mut child)) = self.speaking.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

static SPEECH: Mutex<Option<Speech>> = Mutex::new(None);

/// The first of the two programs that answers.
fn program() -> Option<&'static str> {
    static FOUND: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        ["espeak-ng", "espeak"].into_iter().find(|p| {
            let run = Command::new(p).arg("--version").stdin(Stdio::null()).output();
            run.is_ok_and(|o| o.status.success())
        })
    })
}

/// `--voices` rows: priority, language, age and gender, name, file.
fn parse_voices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace().skip(1);
            let language = words.next()?;
            let name = words.nth(1)?.replace('_', " ");
            Some((language.to_string(), name))
        })
        .collect()
}

fn voices() -> Vec<(String, String)> {
    let Some(program) = program() else { return Vec::new() };
    let out = Command::new(program).arg("--voices").stdin(Stdio::null()).output();
    out.map(|o| parse_voices(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

/// SAPI's rate, -10 to 10, is a third to three times the normal speed.
fn words_per_minute(rate: i32) -> i32 {
    (175.0 * 3f64.powf(f64::from(rate.clamp(-10, 10)) / 10.0)).round() as i32
}

fn start(u: &Utterance) -> Option<Child> {
    let mut command = Command::new(program()?);
    command
        .args(["-v", &u.voice, "-s", &words_per_minute(u.rate).to_string()])
        .args(["-a", &u.volume.clamp(0, 100).to_string(), "--stdin"]);
    // A silent run speaks into nothing.
    if ["WOW_NOSOUND", "WOW_CAPTURE"].iter().any(|v| std::env::var_os(v).is_some()) || cfg!(test) {
        command.args(["-w", "/dev/null"]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The program reads its input whole before it speaks, so this does not wait on the speech.
    let mut input = child.stdin.take()?;
    let text = u.text.clone();
    std::thread::spawn(move || {
        let _ = input.write_all(text.as_bytes());
    });
    Some(child)
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    // A reload keeps what is being said, as the DLL's voice does.
    let g = lua.globals();
    // __classicapi_tts_voices() -> { { language, name }, ... }
    g.set(
        "__classicapi_tts_voices",
        lua.create_function(|lua, ()| {
            let rows = voices().into_iter().map(|(language, name)| [language, name]);
            lua.create_sequence_from(rows)
        })?,
    )?;
    // __classicapi_tts_speak(id, destination, language, text, rate, volume)
    g.set(
        "__classicapi_tts_speak",
        lua.create_function(
            |_, (id, dest, voice, text, rate, volume): (u32, u8, String, mlua::String, i32, i32)| {
                let text = text.to_string_lossy();
                let mut speech = SPEECH.lock().unwrap_or_else(|e| e.into_inner());
                let u = Utterance { id, dest, voice, text, rate, volume };
                speech.get_or_insert_default().queue.push_back(u);
                Ok(())
            },
        )?,
    )?;
    g.set(
        "__classicapi_tts_stop",
        lua.create_function(|_, ()| {
            *SPEECH.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Ok(())
        })?,
    )?;
    // __classicapi_tts_poll() -> { { "STARTED" | "FINISHED" | "FAILED", id, destination }, ... } or
    // nil, and whether anything is left to say
    g.set(
        "__classicapi_tts_poll",
        lua.create_function(|lua, ()| {
            let mut guard = SPEECH.lock().unwrap_or_else(|e| e.into_inner());
            let Some(speech) = guard.as_mut() else { return Ok((None::<Table>, false)) };
            let events = lua.create_table()?;
            let say = |what: &str, id: u32, dest: u8| {
                events.raw_push(lua.create_sequence_from([
                    mlua::Value::String(lua.create_string(what)?),
                    mlua::Value::Number(f64::from(id)),
                    mlua::Value::Number(f64::from(dest)),
                ])?)
            };
            if let Some((id, dest, child)) = speech.speaking.as_mut() {
                match child.try_wait() {
                    Ok(None) => {}
                    Ok(Some(status)) => {
                        say(if status.success() { "FINISHED" } else { "FAILED" }, *id, *dest)?;
                        speech.speaking = None;
                    }
                    Err(_) => {
                        say("FAILED", *id, *dest)?;
                        speech.speaking = None;
                    }
                }
            }
            if speech.speaking.is_none() {
                if let Some(u) = speech.queue.pop_front() {
                    match start(&u) {
                        Some(child) => {
                            say("STARTED", u.id, u.dest)?;
                            speech.speaking = Some((u.id, u.dest, child));
                        }
                        None => say("FAILED", u.id, u.dest)?,
                    }
                }
            }
            let busy = speech.speaking.is_some() || !speech.queue.is_empty();
            Ok((Some(events), busy))
        })?,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_voice_list_reads_language_and_name() {
        let text = "Pty Language       Age/Gender VoiceName          File        Other Languages\n \
                    5  af              --/M      Afrikaans          gmw/af\n \
                    2  en-gb           --/M      English_(Great_Britain) gmw/en   (en 2)\n";
        let want = [("af", "Afrikaans"), ("en-gb", "English (Great Britain)")];
        assert_eq!(super::parse_voices(text), want.map(|(a, b)| (a.to_string(), b.to_string())));
    }

    #[test]
    fn the_rate_is_a_third_to_three_times() {
        assert_eq!([-10, 0, 10].map(super::words_per_minute), [58, 175, 525]);
    }
}
