//! IL2CPP access. All game symbols are resolved BY NAME and cached.
//! The only hardcoded numbers are documented IL2CPP ABI constants.

use crate::api;
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub type Ptr = *mut c_void;

pub fn resolver() -> &'static Resolver<HostIl2Cpp> {
    static R: OnceLock<Resolver<HostIl2Cpp>> = OnceLock::new();
    R.get_or_init(|| Resolver::new(HostIl2Cpp))
}

/// Resolve a class from whichever spelling of the assembly image name the current
/// Hachimi build exposes (some expose `"Foo"`, others `"Foo.dll"`).
pub fn class_in(r: &Resolver<HostIl2Cpp>, images: &[&str], ns: &str, name: &str) -> Option<Ptr> {
    for image in images {
        if let Some(class) = r.class(image, ns, name) {
            api::log_debug(&format!(
                "resolved class: {ns}.{name} from image {image} @ {class:p}"
            ));
            return Some(class);
        }
    }
    api::log_warn(&format!(
        "class not found: {ns}.{name}; searched images {}",
        images.join(", ")
    ));
    None
}

/// Install a Hachimi interceptor hook on `orig_addr`.
pub fn install_hook(orig_addr: Ptr, hook_addr: *mut c_void, label: &str) -> bool {
    let Some(a) = api::api() else { return false };
    if orig_addr.is_null() {
        api::log_error(&format!("hook install failed: null target for {label}"));
        return false;
    }
    let result = unsafe {
        let hachimi = (a.hachimi_instance)();
        if hachimi.is_null() {
            api::log_error(&format!(
                "hook install failed: Hachimi instance is null ({label})"
            ));
            return false;
        }
        let interceptor = (a.hachimi_get_interceptor)(hachimi);
        if interceptor.is_null() {
            api::log_error(&format!(
                "hook install failed: Hachimi interceptor is null ({label})"
            ));
            return false;
        }
        (a.interceptor_hook)(interceptor, orig_addr, hook_addr)
    };
    if result.is_null() {
        api::log_error(&format!("hook install failed: {label} @ {orig_addr:p}"));
        false
    } else {
        api::log_info(&format!("hook installed: {label} @ {orig_addr:p}"));
        true
    }
}

/// Look up the original function trampoline behind one of our hooks.
///
/// A `None` here means the game's own method is skipped; warn once (not per frame)
/// so hot paths never spam the log.
pub unsafe fn trampoline(hook_addr: *mut c_void, label: &str) -> Option<Ptr> {
    let a = api::api()?;
    let hachimi = (a.hachimi_instance)();
    if hachimi.is_null() {
        return None;
    }
    let interceptor = (a.hachimi_get_interceptor)(hachimi);
    if interceptor.is_null() {
        return None;
    }
    let t = (a.interceptor_get_trampoline_addr)(interceptor, hook_addr);
    if t.is_null() {
        static WARNED: AtomicBool = AtomicBool::new(false);
        if !WARNED.swap(true, Ordering::Relaxed) {
            api::log_error(&format!(
                "no trampoline for {label}: the game's original method is being skipped. \
                 Disable the plugin and report this."
            ));
        }
        return None;
    }
    Some(t)
}

type ClassGetTypeFn = unsafe extern "C" fn(Ptr) -> Ptr;
type TypeGetObjectFn = unsafe extern "C" fn(Ptr) -> Ptr;
type ObjectNewFn = unsafe extern "C" fn(Ptr) -> Ptr;

fn runtime_exports() -> Option<(ClassGetTypeFn, TypeGetObjectFn, ObjectNewFn)> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    }

    static EXPORTS: OnceLock<Option<(usize, usize, usize)>> = OnceLock::new();
    let (class_get_type, type_get_object, object_new) = (*EXPORTS.get_or_init(|| {
        let name: Vec<u16> = "GameAssembly.dll\0".encode_utf16().collect();
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if module.is_null() {
            api::log_warn("il2cpp exports unavailable: GameAssembly.dll is not loaded");
            return None;
        }
        let resolve = |symbol: &str| -> Option<usize> {
            let c = CString::new(symbol).ok()?;
            let addr = unsafe { GetProcAddress(module, c.as_ptr()) };
            if addr.is_null() {
                api::log_warn(&format!("il2cpp export missing: {symbol}"));
                None
            } else {
                Some(addr as usize)
            }
        };
        Some((
            resolve("il2cpp_class_get_type")?,
            resolve("il2cpp_type_get_object")?,
            resolve("il2cpp_object_new")?,
        ))
    }))?;

    unsafe {
        Some((
            std::mem::transmute::<usize, ClassGetTypeFn>(class_get_type),
            std::mem::transmute::<usize, TypeGetObjectFn>(type_get_object),
            std::mem::transmute::<usize, ObjectNewFn>(object_new),
        ))
    }
}

/// Obtain the interned `System.Type` object for an `Il2CppClass*`.
pub fn type_object(class: Ptr, name: &str) -> Option<Ptr> {
    let (class_get_type, type_get_object, _) = runtime_exports()?;
    if class.is_null() {
        return None;
    }
    let ty = unsafe { class_get_type(class) };
    if ty.is_null() {
        api::log_warn(&format!("no Il2CppType for {name}"));
        return None;
    }
    let obj = unsafe { type_get_object(ty) };
    if obj.is_null() {
        api::log_warn(&format!("no System.Type for {name}"));
        return None;
    }
    api::log_debug(&format!("resolved type: typeof({name}) @ {obj:p}"));
    Some(obj)
}

/// Allocate a new GC-managed instance of `class` (caller must still invoke its `.ctor`).
pub unsafe fn object_new(class: Ptr) -> Ptr {
    if class.is_null() {
        return std::ptr::null_mut();
    }
    let Some((_, _, new_fn)) = runtime_exports() else {
        return std::ptr::null_mut();
    };
    new_fn(class)
}

// --- IL2CPP ABI constants (x86-64). These are layout facts, not game symbols. ---
/// Offset of `Il2CppClass*` in every managed object header.
const OBJ_CLASS_OFFSET: usize = 0x00;
/// Offset of `max_length` in `Il2CppArray`.
const ARRAY_LEN_OFFSET: usize = 0x18;
/// Offset of the first element in `Il2CppArray`.
const ARRAY_DATA_OFFSET: usize = 0x20;

/// The backend this module talks to. Real implementation forwards to `api::Api`;
/// tests supply a mock.
pub trait Il2CppApi {
    fn get_image(&self, name: &str) -> Ptr;
    fn get_class(&self, image: Ptr, ns: &str, name: &str) -> Ptr;
    fn find_nested_class(&self, parent: Ptr, name: &str) -> Ptr;
    fn method_addr(&self, class: Ptr, name: &str, argc: i32) -> Ptr;
    fn field(&self, class: Ptr, name: &str) -> Ptr;
    unsafe fn read_field_raw(&self, obj: Ptr, field: Ptr, out: *mut u8, len: usize);
    unsafe fn write_field_raw(&self, obj: Ptr, field: Ptr, value: *const u8, len: usize);
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    Class(String, String, String),
    Nested(usize, String),
    Method(usize, String, i32),
    Field(usize, String),
}

pub struct Resolver<A: Il2CppApi> {
    backend: A,
    cache: Mutex<HashMap<Key, usize>>,
    lookups: Mutex<usize>,
}

impl<A: Il2CppApi> Resolver<A> {
    pub fn new(backend: A) -> Self {
        Self {
            backend,
            cache: Mutex::new(HashMap::new()),
            lookups: Mutex::new(0),
        }
    }

    pub fn backend(&self) -> &A {
        &self.backend
    }

    /// Count of raw backend lookups performed — used to assert caching.
    pub fn lookups(&self) -> usize {
        *self.lookups.lock().unwrap()
    }

    fn bump(&self) {
        *self.lookups.lock().unwrap() += 1;
    }

    fn cached(&self, key: Key, resolve: impl FnOnce() -> Ptr) -> Option<Ptr> {
        let cache = self.cache.lock().unwrap();
        if let Some(&hit) = cache.get(&key) {
            return Some(hit as Ptr);
        }
        drop(cache);
        self.bump();
        let p = resolve();
        if p.is_null() {
            // Not cached: a later resolve may succeed once more assemblies load.
            return None;
        }
        self.cache.lock().unwrap().insert(key, p as usize);
        Some(p)
    }

    pub fn class(&self, image: &str, ns: &str, name: &str) -> Option<Ptr> {
        let key = Key::Class(image.into(), ns.into(), name.into());
        let img = self.backend.get_image(image);
        if img.is_null() {
            return None;
        }
        self.cached(key, || self.backend.get_class(img, ns, name))
    }

    pub fn nested(&self, parent: Ptr, name: &str) -> Option<Ptr> {
        let key = Key::Nested(parent as usize, name.into());
        self.cached(key, || self.backend.find_nested_class(parent, name))
    }

    pub fn method(&self, class: Ptr, name: &str, argc: i32) -> Option<Ptr> {
        let key = Key::Method(class as usize, name.into(), argc);
        self.cached(key, || self.backend.method_addr(class, name, argc))
    }

    /// Field lookup walks base classes, so inherited fields resolve on the
    /// derived class (e.g. `_viewInfo`, `<ItemIndex>k__BackingField`).
    pub fn field_of(&self, class: Ptr, name: &str) -> Option<Ptr> {
        let key = Key::Field(class as usize, name.into());
        self.cached(key, || self.backend.field(class, name))
    }
}

/// Read the `Il2CppClass*` out of an object header. Offset-free field lookups on
/// generic types (e.g. `List<T>`) are built on this.
///
/// All of these readers use `read_unaligned`: the pointers come from the game and
/// carry no alignment guarantee we can prove, and an unaligned typed read is UB.
pub unsafe fn object_class(obj: Ptr) -> Ptr {
    if obj.is_null() {
        return std::ptr::null_mut();
    }
    obj.cast::<u8>()
        .add(OBJ_CLASS_OFFSET)
        .cast::<Ptr>()
        .read_unaligned()
}

pub unsafe fn array_len(arr: Ptr) -> usize {
    if arr.is_null() {
        return 0;
    }
    arr.cast::<u8>()
        .add(ARRAY_LEN_OFFSET)
        .cast::<usize>()
        .read_unaligned()
}

pub unsafe fn array_data(arr: Ptr) -> Ptr {
    if arr.is_null() {
        return std::ptr::null_mut();
    }
    arr.cast::<u8>().add(ARRAY_DATA_OFFSET) as Ptr
}

pub unsafe fn read_i32_array(arr: Ptr) -> Vec<i32> {
    let len = array_len(arr);
    if len == 0 || len > 4096 {
        // Sanity bound: a corrupt pointer must not drive a huge allocation.
        return Vec::new();
    }
    let data = array_data(arr) as *const i32;
    (0..len).map(|i| data.add(i).read_unaligned()).collect()
}

pub unsafe fn read_ptr_array(arr: Ptr) -> Vec<Ptr> {
    let len = array_len(arr);
    if len == 0 || len > 4096 {
        return Vec::new();
    }
    let data = array_data(arr) as *const Ptr;
    (0..len).map(|i| data.add(i).read_unaligned()).collect()
}

/// Helper for building `CString`s for the backend without repeating unwraps.
pub fn cstr(s: &str) -> Option<CString> {
    CString::new(s).ok()
}

/// Real backend: forwards to the Hachimi-provided IL2CPP functions.
pub struct HostIl2Cpp;

impl Il2CppApi for HostIl2Cpp {
    fn get_image(&self, name: &str) -> Ptr {
        let (Some(a), Some(n)) = (crate::api::api(), cstr(name)) else {
            return std::ptr::null_mut();
        };
        unsafe { (a.il2cpp_get_assembly_image)(n.as_ptr()) as Ptr }
    }
    fn get_class(&self, image: Ptr, ns: &str, name: &str) -> Ptr {
        let (Some(a), Some(n), Some(c)) = (crate::api::api(), cstr(ns), cstr(name)) else {
            return std::ptr::null_mut();
        };
        unsafe { (a.il2cpp_get_class)(image, n.as_ptr(), c.as_ptr()) }
    }
    fn find_nested_class(&self, parent: Ptr, name: &str) -> Ptr {
        let (Some(a), Some(n)) = (crate::api::api(), cstr(name)) else {
            return std::ptr::null_mut();
        };
        unsafe { (a.il2cpp_find_nested_class)(parent, n.as_ptr()) }
    }
    fn method_addr(&self, class: Ptr, name: &str, argc: i32) -> Ptr {
        let (Some(a), Some(n)) = (crate::api::api(), cstr(name)) else {
            return std::ptr::null_mut();
        };
        unsafe { (a.il2cpp_get_method_addr)(class, n.as_ptr(), argc) }
    }
    fn field(&self, class: Ptr, name: &str) -> Ptr {
        let (Some(a), Some(n)) = (crate::api::api(), cstr(name)) else {
            return std::ptr::null_mut();
        };
        unsafe { (a.il2cpp_get_field_from_name)(class, n.as_ptr()) }
    }
    unsafe fn read_field_raw(&self, obj: Ptr, field: Ptr, out: *mut u8, _len: usize) {
        if let Some(a) = crate::api::api() {
            (a.il2cpp_get_field_value)(obj, field, out as *mut c_void);
        }
    }
    unsafe fn write_field_raw(&self, obj: Ptr, field: Ptr, value: *const u8, _len: usize) {
        if let Some(a) = crate::api::api() {
            (a.il2cpp_set_field_value)(obj, field, value as *const c_void);
        }
    }
}

/// Typed field read: `il2cpp_get_field_value` writes `size_of::<T>()` bytes.
///
/// The bound is `Copy` only — raw pointers do NOT implement `Default`, and `Ptr`
/// is the most common `T` here. A zeroed `T` is the correct miss value for every
/// type we read: null pointer, `0`, `false`.
pub unsafe fn read_field<A: Il2CppApi, T: Copy>(r: &Resolver<A>, obj: Ptr, field: Ptr) -> T {
    let mut out: T = std::mem::zeroed();
    if obj.is_null() || field.is_null() {
        return out;
    }
    r.backend().read_field_raw(
        obj,
        field,
        &mut out as *mut T as *mut u8,
        std::mem::size_of::<T>(),
    );
    out
}

pub unsafe fn write_field<A: Il2CppApi, T: Copy>(r: &Resolver<A>, obj: Ptr, field: Ptr, value: T) {
    if obj.is_null() || field.is_null() {
        return;
    }
    r.backend().write_field_raw(
        obj,
        field,
        &value as *const T as *const u8,
        std::mem::size_of::<T>(),
    );
}

/// Read a `List<T>` into a vector of element pointers, using field-by-name on the
/// list's own runtime class so no generic-layout offsets are hardcoded.
pub unsafe fn read_list<A: Il2CppApi>(r: &Resolver<A>, list: Ptr) -> Vec<Ptr> {
    if list.is_null() {
        return Vec::new();
    }
    let klass = object_class(list);
    let (Some(items_f), Some(size_f)) = (r.field_of(klass, "_items"), r.field_of(klass, "_size"))
    else {
        return Vec::new();
    };
    let items: Ptr = read_field(r, list, items_f);
    let size: i32 = read_field(r, list, size_f);
    if items.is_null() || size <= 0 {
        return Vec::new();
    }
    let mut all = read_ptr_array(items);
    all.truncate(size as usize);
    all
}

/// Read a managed string into a Rust `String`.
pub unsafe fn read_string(s: Ptr) -> Option<String> {
    let a = crate::api::api()?;
    if s.is_null() {
        return None;
    }
    let len = (a.il2cpp_string_length)(s);
    if !(0..=8192).contains(&len) {
        return None;
    }
    let chars = (a.il2cpp_string_chars)(s);
    if chars.is_null() {
        return None;
    }
    let units: Vec<u16> = (0..len as usize)
        .map(|i| chars.add(i).read_unaligned())
        .collect();
    String::from_utf16(&units).ok()
}

/// Allocate a managed string. The returned object is GC-managed; use it immediately.
pub unsafe fn new_string(text: &str) -> Ptr {
    let (Some(a), Some(c)) = (crate::api::api(), cstr(text)) else {
        return std::ptr::null_mut();
    };
    (a.il2cpp_string_new)(c.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Fake backend: records how many raw lookups happened.
    struct Mock {
        calls: RefCell<usize>,
        class_ok: bool,
    }

    impl Il2CppApi for Mock {
        fn get_image(&self, _name: &str) -> Ptr {
            0x1000 as Ptr
        }
        fn get_class(&self, _image: Ptr, _ns: &str, _name: &str) -> Ptr {
            *self.calls.borrow_mut() += 1;
            if self.class_ok {
                0x2000 as Ptr
            } else {
                std::ptr::null_mut()
            }
        }
        fn find_nested_class(&self, _parent: Ptr, _name: &str) -> Ptr {
            *self.calls.borrow_mut() += 1;
            0x2100 as Ptr
        }
        fn method_addr(&self, _class: Ptr, _name: &str, _argc: i32) -> Ptr {
            *self.calls.borrow_mut() += 1;
            0x3000 as Ptr
        }
        fn field(&self, _class: Ptr, _name: &str) -> Ptr {
            *self.calls.borrow_mut() += 1;
            0x4000 as Ptr
        }
        unsafe fn read_field_raw(&self, _obj: Ptr, _f: Ptr, _out: *mut u8, _len: usize) {}
        unsafe fn write_field_raw(&self, _obj: Ptr, _f: Ptr, _v: *const u8, _len: usize) {}
    }

    fn mock(class_ok: bool) -> Resolver<Mock> {
        Resolver::new(Mock {
            calls: RefCell::new(0),
            class_ok,
        })
    }

    #[test]
    fn class_lookup_is_cached() {
        let r = mock(true);
        assert!(r.class("umamusume", "Gallop", "StoryView").is_some());
        assert!(r.class("umamusume", "Gallop", "StoryView").is_some());
        assert_eq!(r.lookups(), 1, "second lookup must hit the cache");
    }

    #[test]
    fn distinct_names_are_cached_separately() {
        let r = mock(true);
        r.class("umamusume", "Gallop", "A");
        r.class("umamusume", "Gallop", "B");
        assert_eq!(r.lookups(), 2);
    }

    #[test]
    fn null_class_yields_none_and_is_not_cached_as_success() {
        let r = mock(false);
        assert!(r.class("umamusume", "Gallop", "Nope").is_none());
    }

    #[test]
    fn method_lookup_is_cached_per_arity() {
        let r = mock(true);
        let c = r.class("umamusume", "Gallop", "X").unwrap();
        let before = r.lookups();
        r.method(c, "SetupText", 1);
        r.method(c, "SetupText", 1);
        r.method(c, "SetupText", 0);
        assert_eq!(r.lookups() - before, 2, "arity is part of the cache key");
    }

    #[test]
    fn array_readers_use_the_il2cpp_layout() {
        // Synthetic Il2CppArray: max_length at +0x18, data at +0x20.
        let mut buf = vec![0u8; 0x20 + 3 * 4];
        buf[0x18..0x20].copy_from_slice(&3usize.to_le_bytes());
        buf[0x20..0x24].copy_from_slice(&7i32.to_le_bytes());
        buf[0x24..0x28].copy_from_slice(&0i32.to_le_bytes());
        buf[0x28..0x2c].copy_from_slice(&(-5i32).to_le_bytes());
        let p = buf.as_mut_ptr() as Ptr;
        unsafe {
            assert_eq!(array_len(p), 3);
            assert_eq!(read_i32_array(p), vec![7, 0, -5]);
        }
    }

    #[test]
    fn read_i32_array_handles_null() {
        unsafe {
            assert!(read_i32_array(std::ptr::null_mut()).is_empty());
        }
    }

    #[test]
    fn object_class_reads_the_header_pointer() {
        let mut obj = vec![0u8; 16];
        obj[0..8].copy_from_slice(&(0xabcdusize).to_le_bytes());
        unsafe {
            assert_eq!(object_class(obj.as_mut_ptr() as Ptr) as usize, 0xabcd);
        }
    }
}
