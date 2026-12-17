//! `EncryptPassword` and `EncryptedServerLogin` (`nampower/file_scripts.cpp`), which only the glue
//! VM gets. The realm's AutoLogin (patch-Y `GlueXML\AutoLogin.lua`) probes them: with both
//! present it shows its Encrypt button, greyed out when `EncryptPassword("test")` fails with
//! "WOW_ENCRYPTION_KEY is not set".
//!
//! The DLL seals the password with Windows DPAPI (`CryptProtectData`, `WOW_ENCRYPTION_KEY` as the
//! entropy) and base64. benilla runs natively and has no DPAPI, so [`seal`] and [`unseal`] fail,
//! and the calls take the DLL's own failure paths ("failed to encrypt/decrypt password"). Every
//! check before that step is the DLL's.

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

/// `EncryptDpapiBase64`: no DPAPI here.
fn seal(_plain: &str, _entropy: &str) -> Option<String> {
    None
}

/// `DecryptDpapiBase64`: no DPAPI here.
fn unseal(_base64: &str, _entropy: &str) -> Option<String> {
    None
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
