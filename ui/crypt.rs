//! `EncryptPassword` and `EncryptedServerLogin` (`nampower/file_scripts.cpp`), which only the glue
//! VM gets. The realm's AutoLogin (patch-Y `GlueXML\AutoLogin.lua`) probes them: with both
//! present it shows its Encrypt button, greyed out when `EncryptPassword("test")` fails with
//! "WOW_ENCRYPTION_KEY is not set".
//!
//! The DLL seals the password with Windows DPAPI (`CryptProtectData`, `WOW_ENCRYPTION_KEY` as the
//! entropy) and base64. benilla runs natively, where there is no DPAPI, so [`seal`] and [`unseal`]
//! stand in for it (the user's choice, 2026-12-17) with what DPAPI gives: a box only this user can
//! open, and only with the same entropy. The user's secret is 32 random bytes in
//! `$XDG_DATA_HOME/benilla-octo/nampower-protect.key` (mode 0600, made on the first seal), outside
//! the game folders as DPAPI's master key sits in the profile, not beside the client. The box is
//! ChaCha20-Poly1305 under HKDF-SHA256(secret, salt = entropy), with a random nonce:
//! base64(1 || nonce || ciphertext || tag). A box from the Windows DLL does not open here (nor
//! does one of ours there): that takes the DLL's failure path, as a foreign DPAPI blob would.
//! Every check around that step is the DLL's.

use mlua::{Lua, MultiValue, Value};

const PREFIX: &str = ":encrypted:";

fn rt(msg: &str) -> mlua::Error {
    mlua::Error::runtime(msg)
}

/// `lua_isstring` then `lua_tostring` (to its first NUL).
fn str_arg(lua: &Lua, v: Option<&Value>) -> mlua::Result<Option<String>> {
    match v {
        Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => Ok(lua.coerce_string(v.clone())?.map(|s| {
            let b = s.as_bytes().to_vec();
            let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            String::from_utf8_lossy(&b[..n]).into_owned()
        })),
        _ => Ok(None),
    }
}

/// `GetEnvVar`: `GetEnvironmentVariableA` copies nothing for an empty value, so empty is unset.
fn key() -> Option<String> {
    std::env::var("WOW_ENCRYPTION_KEY").ok().filter(|k| !k.is_empty())
}

use base64::Engine as _;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};

const BOX_VERSION: u8 = 1;

/// Where the user's secret lives; a test points it elsewhere.
static SECRET_FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn secret_file() -> Option<std::path::PathBuf> {
    if let Some(p) = SECRET_FILE.get() {
        return Some(p.clone());
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))?;
    Some(data.join("benilla-octo").join("nampower-protect.key"))
}

/// The user's secret: read, or (when `create`) made once with only the owner able to read it.
fn secret(create: bool) -> Option<[u8; 32]> {
    let path = secret_file()?;
    if let Ok(b) = std::fs::read(&path) {
        return <[u8; 32]>::try_from(b.as_slice()).ok();
    }
    if !create {
        return None;
    }
    let mut key = [0u8; 32];
    SystemRandom::new().fill(&mut key).ok()?;
    let dir = path.parent()?;
    std::fs::create_dir_all(dir).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        use std::io::Write;
        // create_new: two callers racing keep the first secret.
        match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
            Ok(mut f) => f.write_all(&key).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return secret(false),
            Err(_) => return None,
        }
    }
    #[cfg(not(unix))]
    {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => std::io::Write::write_all(&mut f, &key).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return secret(false),
            Err(_) => return None,
        }
    }
    Some(key)
}

/// The box key: HKDF-SHA256 of the user's secret, salted with the entropy.
fn box_key(secret: &[u8; 32], entropy: &str) -> Option<LessSafeKey> {
    struct Len;
    impl ring::hkdf::KeyType for Len {
        fn len(&self) -> usize {
            32
        }
    }
    let prk = ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, entropy.as_bytes()).extract(secret);
    let mut k = [0u8; 32];
    prk.expand(&[b"nampower EncryptPassword"], Len).ok()?.fill(&mut k).ok()?;
    UnboundKey::new(&CHACHA20_POLY1305, &k).ok().map(LessSafeKey::new)
}

/// `EncryptDpapiBase64`'s stand-in.
fn seal(plain: &str, entropy: &str) -> Option<String> {
    let key = box_key(&secret(true)?, entropy)?;
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).ok()?;
    let mut data = plain.as_bytes().to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut data).ok()?;
    let mut out = Vec::with_capacity(1 + NONCE_LEN + data.len());
    out.push(BOX_VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&data);
    Some(base64::engine::general_purpose::STANDARD.encode(out))
}

/// `DecryptDpapiBase64`'s stand-in.
fn unseal(text: &str, entropy: &str) -> Option<String> {
    let raw = base64::engine::general_purpose::STANDARD.decode(text.trim()).ok()?;
    let (&version, rest) = raw.split_first()?;
    if version != BOX_VERSION || rest.len() < NONCE_LEN {
        return None;
    }
    let (nonce, sealed) = rest.split_at(NONCE_LEN);
    let key = box_key(&secret(false)?, entropy)?;
    let mut data = sealed.to_vec();
    let plain = key
        .open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::empty(), &mut data)
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // EncryptPassword(password): an already sealed value comes back as it is; else the key, then
    // ":encrypted:" .. base64(DPAPI(password)).
    g.set(
        "EncryptPassword",
        lua.create_function(|lua, args: MultiValue| {
            let password = str_arg(lua, args.front())?.ok_or_else(|| rt("Usage: EncryptPassword(password)"))?;
            if password.starts_with(PREFIX) {
                return Ok(password);
            }
            let entropy = key().ok_or_else(|| rt("EncryptPassword: WOW_ENCRYPTION_KEY is not set"))?;
            let sealed = seal(&password, &entropy).ok_or_else(|| rt("EncryptPassword: failed to encrypt password"))?;
            Ok(format!("{PREFIX}{sealed}"))
        })?,
    )?;
    // EncryptedServerLogin(username, sealed): the prefix, the key, the unsealed password, then
    // `CGlueMgr::Login` (`0x46afb0`), the call `DefaultServerLogin` makes after its argument checks.
    let login: Option<mlua::Function> = g.get("DefaultServerLogin").ok();
    g.set(
        "EncryptedServerLogin",
        lua.create_function(move |lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(user), Some(sealed)) = (str_arg(lua, a.first())?, str_arg(lua, a.get(1))?) else {
                return Err(rt("Usage: EncryptedServerLogin(username, encryptedPasswordBase64String)"));
            };
            let Some(body) = sealed.strip_prefix(PREFIX) else {
                return Err(rt("EncryptedServerLogin: encrypted password must start with :encrypted:"));
            };
            let entropy = key().ok_or_else(|| rt("EncryptedServerLogin: WOW_ENCRYPTION_KEY is not set"))?;
            let password = unseal(body, &entropy).ok_or_else(|| rt("EncryptedServerLogin: failed to decrypt password"))?;
            if let Some(login) = &login {
                login.call::<()>((user, password))?;
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_opens_with_the_same_entropy_only() {
        let dir = std::env::temp_dir().join(format!("np_crypt_test_{}", std::process::id()));
        let _ = SECRET_FILE.set(dir.join("k").join("nampower-protect.key"));
        let boxed = seal("hunter2", "entropy-a").unwrap();
        assert_eq!(unseal(&boxed, "entropy-a").as_deref(), Some("hunter2"));
        assert_eq!(unseal(&boxed, "entropy-b"), None);
        assert_ne!(seal("hunter2", "entropy-a").unwrap(), boxed, "a fresh nonce each time");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(SECRET_FILE.get().unwrap()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(unseal("not base64!", "entropy-a"), None);

        // Through Lua: the key's absence, then a sealed login reaching DefaultServerLogin.
        let lua = Lua::new();
        lua.load("function DefaultServerLogin(u, p) LOGGED = u .. '/' .. p end").exec().unwrap();
        install(&lua).unwrap();
        // SAFETY: the only test that touches this variable.
        unsafe { std::env::remove_var("WOW_ENCRYPTION_KEY") };
        let err = lua.load(r#"EncryptPassword("test")"#).exec().unwrap_err().to_string();
        assert!(err.contains("EncryptPassword: WOW_ENCRYPTION_KEY is not set"), "{err}");
        unsafe { std::env::set_var("WOW_ENCRYPTION_KEY", "k1") };
        let sealed: String = lua.load(r#"return EncryptPassword("pw")"#).eval().unwrap();
        assert!(sealed.starts_with(":encrypted:"));
        lua.load(format!("EncryptedServerLogin('me', '{sealed}')")).exec().unwrap();
        let logged: String = lua.globals().get("LOGGED").unwrap();
        assert_eq!(logged, "me/pw");
        unsafe { std::env::set_var("WOW_ENCRYPTION_KEY", "k2") };
        let err = lua.load(format!("EncryptedServerLogin('me', '{sealed}')")).exec().unwrap_err().to_string();
        assert!(err.contains("failed to decrypt password"), "{err}");
        unsafe { std::env::remove_var("WOW_ENCRYPTION_KEY") };
    }
}
