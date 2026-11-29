//! Raw Node-API callbacks for the calls a server makes once per request or
//! page: `get`, `getInto` and `rangePacked`. They replace the generated
//! methods of the same names on both classes' prototypes at load, with the
//! same arguments, results and errors, and skip the generated glue's
//! per-call borrow bookkeeping, which costs as much as the read itself.
//!
//! That bookkeeping keeps a `&mut T` from aliasing another reference to the
//! same instance. These callbacks read every JavaScript input first, which
//! can run getters and so other methods of the same instance, and only then
//! form a reference to it, which they drop before returning and while
//! holding it run no JavaScript. No method of these classes takes `&mut
//! self`, and each takes its handle through a `RefCell`.
//!
//! A receiver must carry the class's type tag, as the generated glue
//! requires, and its first word must be this binary's [`owner`] address: the
//! tag is the same in every build of one version of the addon, and a second
//! copy loaded in the same process could wrap a different layout. The
//! receiver stays reachable, so it cannot be finalized, while the call that
//! names it runs.
// Test builds of `napi-derive` register no module hook, so nothing calls these.
#![cfg_attr(test, allow(dead_code))]
use super::{LiveDatabase, RangeRequest, ReadOnlyLiveDatabase, Reader, Slot};
use napi::bindgen_prelude::{
    BufferSlice, FromNapiValue, JsObjectValue, Object, ToNapiValue, TypeTag,
};
use napi::{Env, Error, JsError, JsValue, Result, Status, Unknown, check_status, sys};
use std::{ffi::CStr, panic::AssertUnwindSafe, ptr};

const MAX_ARGS: usize = 2;

/// A byte whose address differs in every loaded copy of this binary.
static OWNER: u8 = 0;

/// The value an instance created by this binary keeps in its first word.
pub(super) fn owner() -> usize {
    std::ptr::addr_of!(OWNER) as usize
}

/// The receiver and the first two arguments; missing ones are `undefined`.
struct Call {
    env: sys::napi_env,
    this: sys::napi_value,
    args: [sys::napi_value; MAX_ARGS],
}

/// # Safety
/// `env` and `info` are those Node passed to the running callback.
unsafe fn call(env: sys::napi_env, info: sys::napi_callback_info) -> Result<Call> {
    let mut argc = MAX_ARGS;
    let mut args = [ptr::null_mut(); MAX_ARGS];
    let mut this = ptr::null_mut();
    check_status!(unsafe {
        sys::napi_get_cb_info(
            env,
            info,
            &mut argc,
            args.as_mut_ptr(),
            &mut this,
            ptr::null_mut(),
        )
    })?;
    Ok(Call { env, this, args })
}

/// The instance a receiver wraps, once its class type tag is verified.
///
/// # Safety
/// `this` is the running callback's receiver; the reference must not outlive
/// the callback.
unsafe fn receiver<'a, T: TypeTag>(env: sys::napi_env, this: sys::napi_value) -> Result<&'a T> {
    let mut matches = false;
    check_status!(
        unsafe { sys::napi_check_object_type_tag(env, this, &T::type_tag(), &mut matches) },
        "Kasumi method called on an incompatible receiver"
    )?;
    if !matches {
        return Err(Error::new(
            Status::InvalidArg,
            "Kasumi method called on an incompatible receiver",
        ));
    }
    let mut native = ptr::null_mut();
    check_status!(unsafe { sys::napi_unwrap(env, this, &mut native) })?;
    if native.is_null() {
        return Err(Error::from_reason("Kasumi database is not initialized"));
    }
    // The tag proves that some build of this class wrapped the object, so
    // the allocation holds at least its first word, initialized. Only this
    // binary writes its own address there.
    if unsafe { native.cast::<usize>().read() } != owner() {
        return Err(Error::new(
            Status::InvalidArg,
            "Kasumi method called on an instance from another copy of the addon",
        ));
    }
    // The wrapper owns the allocation until the object is collected.
    Ok(unsafe { &*native.cast::<T>() })
}

/// Run a callback body, turning an error or panic into a thrown JavaScript
/// error, as the generated glue does.
///
/// # Safety
/// `env` and `info` are those Node passed to the running callback.
unsafe fn run(
    env: sys::napi_env,
    info: sys::napi_callback_info,
    body: impl FnOnce(Call) -> Result<sys::napi_value>,
) -> sys::napi_value {
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| body(unsafe { call(env, info) }?)))
        .unwrap_or_else(|_| Err(Error::from_reason("Kasumi native panic")));
    match result {
        Ok(value) => value,
        Err(error) => {
            unsafe { JsError::from(error).throw_into(env) };
            ptr::null_mut()
        }
    }
}

/// Access to the handle slot of either class.
trait Handle: TypeTag + 'static {
    type Db: Reader;
    fn slot(&self) -> &Slot<Self::Db>;
}

impl Handle for LiveDatabase {
    type Db = kasumi_frozen_run::LiveDb;
    fn slot(&self) -> &Slot<Self::Db> {
        &self.db
    }
}

impl Handle for ReadOnlyLiveDatabase {
    type Db = kasumi_frozen_run::ReadOnlyLiveDb;
    fn slot(&self) -> &Slot<Self::Db> {
        &self.db
    }
}

unsafe extern "C" fn get<T: Handle>(
    env: sys::napi_env,
    info: sys::napi_callback_info,
) -> sys::napi_value {
    unsafe {
        run(env, info, |call| {
            let key = Unknown::from_napi_value(call.env, call.args[0])?;
            let handle = receiver::<T>(call.env, call.this)?;
            let value = handle.slot().get(&Env::from(call.env), key)?;
            match value {
                Some(value) => <&BufferSlice<'_>>::to_napi_value(call.env, &value),
                None => null(call.env),
            }
        })
    }
}

unsafe extern "C" fn get_into<T: Handle>(
    env: sys::napi_env,
    info: sys::napi_callback_info,
) -> sys::napi_value {
    unsafe {
        run(env, info, |call| {
            let key = Unknown::from_napi_value(call.env, call.args[0])?;
            let destination = Unknown::from_napi_value(call.env, call.args[1])?;
            let handle = receiver::<T>(call.env, call.this)?;
            match handle.slot().get_into(key, destination)? {
                Some(length) => u32::to_napi_value(call.env, length),
                None => null(call.env),
            }
        })
    }
}

unsafe extern "C" fn range_packed<T: Handle>(
    env: sys::napi_env,
    info: sys::napi_callback_info,
) -> sys::napi_value {
    unsafe {
        run(env, info, |call| {
            let options = Object::from_napi_value(call.env, call.args[0])?;
            // Its getters run here, before the instance is borrowed.
            let request = RangeRequest::parse(&options)?;
            let handle = receiver::<T>(call.env, call.this)?;
            let page = handle.slot().range_packed(&Env::from(call.env), &request)?;
            <&BufferSlice<'_>>::to_napi_value(call.env, &page)
        })
    }
}

/// # Safety
/// `env` is the running callback's environment.
unsafe fn null(env: sys::napi_env) -> Result<sys::napi_value> {
    let mut value = ptr::null_mut();
    check_status!(unsafe { sys::napi_get_null(env, &mut value) })?;
    Ok(value)
}

type Callback = unsafe extern "C" fn(sys::napi_env, sys::napi_callback_info) -> sys::napi_value;

/// Replace the generated methods on one class's prototype.
fn install<T: Handle>(env: &Env, exports: &Object<'_>, class: &str) -> Result<()> {
    let constructor: Unknown<'_> = exports.get_named_property(class)?;
    let mut prototype = ptr::null_mut();
    check_status!(
        unsafe {
            sys::napi_get_named_property(
                env.raw(),
                constructor.raw(),
                c"prototype".as_ptr(),
                &mut prototype,
            )
        },
        "Kasumi class {class} has no prototype"
    )?;
    let methods: [(&CStr, Callback); 3] = [
        (c"get", get::<T>),
        (c"getInto", get_into::<T>),
        (c"rangePacked", range_packed::<T>),
    ];
    for (name, callback) in methods {
        let mut function = ptr::null_mut();
        check_status!(unsafe {
            sys::napi_create_function(
                env.raw(),
                name.as_ptr(),
                name.count_bytes() as isize,
                Some(callback),
                ptr::null_mut(),
                &mut function,
            )
        })?;
        // Keep the generated property's attributes: writable, configurable,
        // not enumerable.
        let descriptor = sys::napi_property_descriptor {
            utf8name: name.as_ptr(),
            name: ptr::null_mut(),
            method: None,
            getter: None,
            setter: None,
            value: function,
            attributes: sys::PropertyAttributes::writable | sys::PropertyAttributes::configurable,
            data: ptr::null_mut(),
        };
        check_status!(unsafe {
            sys::napi_define_properties(env.raw(), prototype, 1, &descriptor)
        })?;
    }
    Ok(())
}

#[napi_derive::napi(module_exports)]
pub fn install_fast_methods(exports: Object<'_>, env: Env) -> Result<()> {
    install::<LiveDatabase>(&env, &exports, "LiveDatabase")?;
    install::<ReadOnlyLiveDatabase>(&env, &exports, "ReadOnlyLiveDatabase")
}
