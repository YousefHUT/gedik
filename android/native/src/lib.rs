//! Android uygulamasının `Core` sınıfından çağırdığı işlevler.

#![cfg(target_os = "android")]

mod service;

use jni::errors::{Error, ThrowRuntimeExAndDefault};
use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong};
use jni::{Env, EnvUnowned};
use std::os::fd::{FromRawFd, OwnedFd};

/// Çekirdeği verilen VPN arayüzüyle başlatır; başlayamazsa Java tarafında hata fırlatır.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_yousefhut_gedik_Core_start<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    descriptor: jint,
    dns: JString<'a>,
) {
    // SAFETY: Uygulama arayüzü `detachFd` ile bırakır; numaranın tek sahibi artık burasıdır.
    let tunnel = unsafe { OwnedFd::from_raw_fd(descriptor) };
    env.with_env(|env: &mut Env| -> Result<(), Error> {
        let dns = dns.try_to_string(env)?;
        service::start(tunnel, &dns).map_err(|error| Error::ParseFailed(error.to_string()))
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Çekirdeği durdurur ve VPN arayüzünü kapatır.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_yousefhut_gedik_Core_stop(_: EnvUnowned, _: JClass) {
    service::stop();
}

/// Yeni ağın DNS sunucularını bildirir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_yousefhut_gedik_Core_enterNetwork<'a>(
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
pub extern "system" fn Java_io_github_yousefhut_gedik_Core_status(
    _: EnvUnowned,
    _: JClass,
) -> jlong {
    service::status()
}

/// Siteye bağlanmayı dener ve sonucu okunur metin olarak verir; birkaç saniye sürebilir.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_yousefhut_gedik_Core_test<'a>(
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
