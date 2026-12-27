//! A plugin host DLL over a built-in DLL: its exports take the place of the built-in ones, which it reaches with
//! `ctx.next()` (an asynchronous call: host_call.rs).

use crate::api::ApiResult;
use crate::config_json::parse_config;
use crate::host_dll::{GuestMem, HOST_CALL_ARGS, HostCallResult, HostCallStatus, HostDlls, HostEvent, HostMailbox};
use crate::kernel::tests::util::{api, call_def, host_thread, map, ret};
use crate::mem;
use crate::testing::fake_emu;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const SCRATCH: u32 = 0x0003_0000;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
const ROM_FILE: &str = "\\Windows\\AddrBook.exe";
const PROFILE: &str = r#"{"hostDlls":[{"name":"coredll.dll","exports":["GetFileAttributesW","GetTickCount","Sleep","GetLastError"]}]}"#;

/// The plugin: GetFileAttributesW knows one more file, GetTickCount adds 1000 to the built-in value, Sleep only
/// awaits the built-in one, GetLastError is declared but not implemented. Every async export awaits ctx.next() at
/// once, as `async (ctx, ...a) => f(await ctx.next())` would.
struct Over {
    mailbox: HostMailbox,
    names: RefCell<HashMap<u32, String>>,
    log: Rc<RefCell<Vec<String>>>,
}

impl HostDlls for Over {
    fn call(&self, id: u32, _dll: &str, name: &str, args: &[u32; HOST_CALL_ARGS], mem: &mut dyn GuestMem) -> HostCallStatus {
        self.log.borrow_mut().push(format!("call {name}"));
        match name {
            "GetFileAttributesW" if read_wide(mem, args[0]) == ROM_FILE => {
                HostCallStatus::Done(HostCallResult { ret: FILE_ATTRIBUTE_NORMAL, last_error: None })
            }
            "GetFileAttributesW" | "GetTickCount" | "Sleep" => {
                self.names.borrow_mut().insert(id, name.to_string());
                self.mailbox.push(id, HostEvent::Next);
                HostCallStatus::Pending
            }
            _ => HostCallStatus::Missing,
        }
    }
    fn next_result(&self, id: u32, ret: u32, _mem: &mut dyn GuestMem) {
        let name = self.names.borrow()[&id].clone();
        self.log.borrow_mut().push(format!("next {name} = 0x{ret:x}"));
        let ret = if name == "GetTickCount" { ret + 1000 } else { ret };
        self.mailbox.push(id, HostEvent::Settled(HostCallResult { ret, last_error: None }));
    }
    fn take_event(&self, id: u32) -> Option<HostEvent> {
        self.mailbox.take(id)
    }
    fn has_event(&self, id: u32) -> bool {
        self.mailbox.has(id)
    }
    fn forget(&self, id: u32) {
        self.mailbox.forget(id);
    }
}

fn read_wide(mem: &mut dyn GuestMem, addr: u32) -> String {
    let mut units = Vec::new();
    let mut b = [0u8; 2];
    while mem.read(addr + 2 * units.len() as u32, &mut b) && b != [0, 0] {
        units.push(u16::from_le_bytes(b));
    }
    String::from_utf16_lossy(&units)
}

fn wide(emu: &mut crate::Emu, addr: u32, s: &str) -> u32 {
    let b: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    mem::write(emu, addr, &b);
    addr
}

fn setup() -> (crate::Emu, Rc<RefCell<Vec<String>>>) {
    let (mut emu, _) = fake_emu(parse_config(PROFILE.as_bytes()).unwrap());
    let log = Rc::new(RefCell::new(Vec::new()));
    emu.set_host_dlls(Box::new(Over { mailbox: HostMailbox::default(), names: RefCell::default(), log: log.clone() }));
    host_thread(&mut emu);
    map(&mut emu, SCRATCH, 0x1000);
    (emu, log)
}

#[test]
fn plugin_exports_take_the_place_of_built_in_ones() {
    let (mut emu, log) = setup();
    let rom = wide(&mut emu, SCRATCH, ROM_FILE);
    let other = wide(&mut emu, SCRATCH + 0x100, "\\Windows\\Nothere.exe");
    // The plugin answers for the file it knows; for the rest it awaits the built-in implementation, whose result
    // (INVALID_FILE_ATTRIBUTES, all bits set) comes through as it is.
    assert_eq!(ret(api(&mut emu, "GetFileAttributesW", &[rom])), FILE_ATTRIBUTE_NORMAL);
    assert_eq!(ret(api(&mut emu, "GetFileAttributesW", &[other])), INVALID_FILE_ATTRIBUTES);
    // The plugin changes the built-in value.
    let builtin = emu.api.original("coredll.dll", "GetTickCount").unwrap();
    let before = ret(call_def(&mut emu, builtin, &[], 0, false));
    let t = ret(api(&mut emu, "GetTickCount", &[]));
    assert!((before + 1000..before + 1100).contains(&t), "{before} -> {t}");
    // Declared, not implemented by the host: the built-in one runs.
    let builtin = emu.api.original("coredll.dll", "GetLastError").unwrap();
    assert_eq!(ret(api(&mut emu, "GetLastError", &[])), ret(call_def(&mut emu, builtin, &[], 0, false)));
    assert!(emu.host_pending.is_empty());
    assert_eq!(log.borrow()[..3], ["call GetFileAttributesW", "call GetFileAttributesW", "next GetFileAttributesW = 0xffffffff"]);
}

#[test]
fn a_blocking_built_in_waits_without_running_the_plugin_again() {
    let (mut emu, log) = setup();
    let def = emu.api.get("coredll.dll", "Sleep").unwrap();
    // The built-in Sleep blocks: the thread waits in it.
    assert!(matches!(call_def(&mut emu, def, &[50], 0, false), ApiResult::Block(_)));
    assert!(!emu.host_pending.is_empty());
    // Woken by its timeout, Sleep runs again and returns; its value goes to the plugin, whose result ends the call.
    assert!(matches!(call_def(&mut emu, def, &[50], 1, true), ApiResult::Ret(0)));
    assert!(emu.host_pending.is_empty());
    assert_eq!(*log.borrow(), ["call Sleep", "next Sleep = 0x0"]);
}

#[test]
fn imports_and_get_proc_address_reach_the_plugin() {
    let (mut emu, log) = setup();
    let lib = wide(&mut emu, SCRATCH, "coredll.dll");
    let h = ret(api(&mut emu, "LoadLibraryW", &[lib]));
    assert_eq!(Some(h), crate::loader::modules::hle_handle("coredll.dll"), "the built-in module, not a second one");
    let name = wide(&mut emu, SCRATCH + 0x40, "GetTickCount");
    let addr = ret(api(&mut emu, "GetProcAddressW", &[h, name]));
    let def = crate::loader::api_for_thunk(&emu, addr).unwrap();
    call_def(&mut emu, def, &[], 0, false);
    assert_eq!(log.borrow().first().map(String::as_str), Some("call GetTickCount"));
}
