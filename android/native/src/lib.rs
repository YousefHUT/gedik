//! Android uygulamasının `Core` sınıfından çağırdığı işlevler.

#![cfg(target_os = "android")]

mod service;
mod settings;

use jni::errors::{Error, ThrowRuntimeExAndDefault};
use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong};
use jni::{Env, EnvUnowned};
use std::os::fd::{FromRawFd, OwnedFd};

/// Çekirdeği verilen VPN arayüzüyle başlatır; başlayamazsa Java tarafında hata fırlatır.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_start<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    descriptor: jint,
    dns: JString<'a>,
    settings: JString<'a>,
    cache: JString<'a>,
) {
    // SAFETY: Uygulama arayüzü `detachFd` ile bırakır; numaranın tek sahibi artık burasıdır.
    let tunnel = unsafe { OwnedFd::from_raw_fd(descriptor) };
    env.with_env(|env: &mut Env| -> Result<(), Error> {
        let dns = dns.try_to_string(env)?;
        let (settings, cache) = (settings.try_to_string(env)?, cache.try_to_string(env)?);
        service::start(tunnel, &dns, settings.into(), cache.into())
            .map_err(|error| Error::ParseFailed(error.to_string()))
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Çekirdeği durdurur ve VPN arayüzünü kapatır.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_stop(_: EnvUnowned, _: JClass) {
    service::stop();
}

/// Yeni ağın DNS sunucularını bildirir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_enterNetwork<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    dns: JString<'a>,
) {
    env.with_env(|env: &mut Env| -> Result<(), Error> {
        service::enter_network(&dns.try_to_string(env)?);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Gedik üzerinden açılan alan adı sayısını verir; şifreli DNS'e ulaşılamıyorsa -1 döner.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_status(_: EnvUnowned, _: JClass) -> jlong {
    service::status()
}

/// Siteye bağlanmayı dener ve sonucu okunur metin olarak verir; birkaç saniye sürebilir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_test<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    site: JString<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> {
        let site = site.try_to_string(env)?;
        env.new_string(service::test(&site))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Ayarın metin hâlini verir; ayar okunamazsa boş metin döner.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_read<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    folder: JString<'a>,
    key: JString<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> {
        let (folder, key) = (folder.try_to_string(env)?, key.try_to_string(env)?);
        env.new_string(settings::read(&folder, &key).unwrap_or_default())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Ayarı denetleyip kaydeder ve çalışan çekirdeğe okutur; sorun varsa açıklamasını, yoksa boş metin döner.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_write<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    folder: JString<'a>,
    key: JString<'a>,
    value: JString<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> {
        let (folder, key) = (folder.try_to_string(env)?, key.try_to_string(env)?);
        let problem = match settings::write(&folder, &key, &value.try_to_string(env)?) {
            Ok(()) => {
                service::reload();
                String::new()
            }
            Err(error) => error.to_string(),
        };
        env.new_string(problem)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Adres engellemenin durumunu anlatan metni verir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_filterStatus<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> { env.new_string(service::filter_status()) })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Engelleme listelerini günceller ve sonucu anlatan metni verir; uzun sürebilir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_updateLists<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> { env.new_string(service::update_lists()) })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Kayıttaki soruları satır satır verir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_tr_com_yousefhut_gedik_Core_queries<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env: &mut Env| -> Result<_, Error> { env.new_string(service::queries()) })
        .resolve::<ThrowRuntimeExAndDefault>()
}
