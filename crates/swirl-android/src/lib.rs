pub mod engine;

use crate::engine::SwirlEngine;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use khronos_egl as egl;
use swirl_core::config::CoreConfig;

type EglInstance = egl::DynamicInstance<egl::EGL1_0>;

struct AndroidHandle {
    engine: SwirlEngine,
    // Keep the dynamically loaded libEGL handle alive until after `engine` (and its GlRenderer)
    // has been dropped.
    _egl: EglInstance,
}

fn load_gles_context() -> Result<(glow::Context, EglInstance), String> {
    let egl = unsafe {
        EglInstance::load_required_from_filename("libEGL.so")
            .or_else(|_| EglInstance::load_required_from_filename("libEGL.so.1"))
            .map_err(|e| format!("failed to load libEGL: {e}"))?
    };
    let gl = unsafe {
        glow::Context::from_loader_function(|name| {
            egl.get_proc_address(name)
                .map_or(std::ptr::null(), |p| p as *const _)
        })
    };
    Ok((gl, egl))
}

fn read_jstring(env: &mut JNIEnv, input: &JString) -> Option<String> {
    match env.get_string(input) {
        Ok(s) => Some(s.into()),
        Err(_) => {
            if let Ok(true) = env.exception_check() {
                let _ = env.exception_clear();
            }
            None
        }
    }
}

unsafe fn with_handle_mut<R>(
    handle: jlong,
    f: impl FnOnce(&mut SwirlEngine) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    let ptr = handle as usize as *mut AndroidHandle;
    Some(f(&mut (*ptr).engine))
}

unsafe fn destroy_android_handle(handle: jlong) {
    if handle == 0 {
        return;
    }
    let ptr = handle as usize as *mut AndroidHandle;
    drop(Box::from_raw(ptr));
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeCreate(
    mut env: JNIEnv,
    _class: JClass,
    config_toml: JString,
) -> jlong {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(toml) = read_jstring(&mut env, &config_toml) else {
            return 0;
        };
        let mut engine = match SwirlEngine::new_headless(&toml) {
            Ok(engine) => engine,
            Err(_) => return 0,
        };
        let (gl, egl) = match load_gles_context() {
            Ok(pair) => pair,
            Err(_) => return 0,
        };
        if engine.attach_gl(gl).is_err() {
            return 0;
        }
        let handle = Box::new(AndroidHandle { engine, _egl: egl });
        Box::into_raw(handle) as usize as jlong
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeDestroy(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        destroy_android_handle(handle);
    }));
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeUpdateConfig(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    config_toml: JString,
) -> jboolean {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle == 0 {
            return JNI_FALSE;
        }
        let Some(toml) = read_jstring(&mut env, &config_toml) else {
            return JNI_FALSE;
        };
        let updated =
            unsafe { with_handle_mut(handle, |engine| engine.update_config(&toml).is_ok()) };
        if updated == Some(true) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeResize(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    width: jint,
    height: jint,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle == 0 {
            return;
        }
        let w = width.max(0) as u32;
        let h = height.max(0) as u32;
        unsafe {
            with_handle_mut(handle, |engine| engine.resize(w, h));
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeOnTouch(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    nx: jfloat,
    ny: jfloat,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle == 0 {
            return;
        }
        unsafe {
            with_handle_mut(handle, |engine| engine.on_touch(nx, ny));
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeSetOccluded(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    occluded: jboolean,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle == 0 {
            return;
        }
        let is_occluded = occluded == JNI_TRUE;
        unsafe {
            with_handle_mut(handle, |engine| engine.set_occluded(is_occluded));
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeStepAndRender(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    dt_sec: jdouble,
    on_battery: jboolean,
) -> jint {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if handle == 0 {
            return 0;
        }
        let battery = on_battery == JNI_TRUE;
        let fps =
            unsafe { with_handle_mut(handle, |engine| engine.step_and_render(dt_sec, battery)) };
        fps.unwrap_or(0) as jint
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_nativeDefaultConfigToml(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let toml = CoreConfig::default().to_toml_string();
        match env.new_string(toml) {
            Ok(s) => s.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_null_android_handle_safety() {
        unsafe {
            destroy_android_handle(0);
            let res = with_handle_mut(0, |engine| engine.resize(100, 100));
            assert!(res.is_none());
        }
    }
}
