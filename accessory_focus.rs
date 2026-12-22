//! Leitura do foco da roda para o ensaio com VISE. Sem gravação no jogo.
#[cfg(not(all(windows, target_arch = "x86_64")))]
compile_error!("O diagnóstico requer Windows x64.");
const TITLE: (u32, u32) = (0x6AF783D4, 184995840);
const RUNNERS: [(u32, u32); 2] = [(0x6b28d0d3, 83345408), (0x6b28ceed, 83492864)];
const QUICK: u32 = 0x2c790e9c;
const PAUSE: u32 = 0x01c46ad2;
const SHOP: u32 = 0x4ce02008;
const ROOT: u32 = 0xaae9639c;
const HUD_MGR: usize = 0x0999abd8;
const STATE: usize = 0x04df8430;
const BINDINGS: usize = 0x09e24da8;
const FLAGS: [usize; 4] = [0x09848c01, 0x0abbe2e0, 0x0abbe2e1, 0x07446278];
const PLAYER: usize = 0x0ab56e38;

// Códigos de sonda (roda_probe) quando a leitura não chega aos quatro bytes do cartão.
// 0 = leitura ainda não gravou um código (não deve aparecer numa linha RodaFoco).
// 0x10 = jogo/base não reconhecidos; 0x11..0x14 = FLAGS[k] diferente de zero;
// 0x15 = leitura da roda falhou; 0x16 = roda lida, porém não visível.
// 1 = registro da roda não resolvido; 2 = objeto não resolvido; 3 = leitura instável.
// 4 seguido de quatro bytes = leitura concluída (página, tipo, grupo, cartão).
const P_GAME: u64 = 0x10;
const P_FLAG: u64 = 0x11;
const P_RADIAL_ERR: u64 = 0x15;
const P_HIDDEN: u64 = 0x16;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn ReadProcessMemory(
        process: isize,
        at: usize,
        buffer: *mut u8,
        len: usize,
        n: *mut usize,
    ) -> i32;
    fn K32EnumProcessModules(process: isize, buf: *mut usize, len: u32, needed: *mut u32) -> i32;
}
trait Reader {
    fn bytes<const N: usize>(&self, p: usize) -> Option<[u8; N]>;
    fn u8(&self, p: usize) -> Option<u8> {
        Some(self.bytes::<1>(p)?[0])
    }
    fn u16(&self, p: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(p)?))
    }
    fn u32(&self, p: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(p)?))
    }
    fn ptr(&self, p: usize) -> Option<usize> {
        let n = usize::from_le_bytes(self.bytes(p)?);
        (0x10000..0x800000000000).contains(&n).then_some(n)
    }
}
struct Local;
impl Reader for Local {
    fn bytes<const N: usize>(&self, p: usize) -> Option<[u8; N]> {
        let mut buf = [0u8; N];
        let mut n = 0;
        // Só o próprio processo. A API rejeita páginas já liberadas ou inacessíveis.
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), p, buf.as_mut_ptr(), N, &mut n) };
        (ok != 0 && n == N).then_some(buf)
    }
}
fn identity(r: &impl Reader, p: usize) -> Option<(u32, u32)> {
    if r.u16(p)? != 0x5a4d {
        return None;
    }
    let off = r.u32(p + 60)? as usize;
    if !(64..=4096).contains(&off) {
        return None;
    }
    let pe = p + off;
    if r.u32(pe)? != 0x4550 || r.u16(pe + 4)? != 0x8664 || r.u16(pe + 24)? != 0x20b {
        return None;
    }
    Some((r.u32(pe + 8)?, r.u32(pe + 80)?))
}
fn title() -> Option<usize> {
    let mut modules = [0usize; 1024];
    let mut len = 0u32;
    let cap = std::mem::size_of_val(&modules) as u32;
    let ok =
        unsafe { K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), cap, &mut len) };
    if ok == 0 || len > cap {
        return None;
    }
    let mut candidates = modules[..len as usize / 8]
        .iter()
        .copied()
        .filter(|&p| identity(&Local, p) == Some(TITLE));
    let p = candidates.next()?;
    candidates.next().is_none().then_some(p)
}
fn visible(r: &impl Reader, b: usize, t: usize, n: usize, key: u32) -> Option<bool> {
    let (mut l, mut h) = (0, n);
    while l < h {
        let mid = (l + h) / 2;
        let e = t + 16 * mid;
        match r.u32(e)?.cmp(&key) {
            std::cmp::Ordering::Less => l = mid + 1,
            std::cmp::Ordering::Greater => h = mid,
            std::cmp::Ordering::Equal => {
                let c = r.ptr(e + 8)?;
                let v = r.ptr(c)?;
                if r.ptr(v + 0x28)? != b + STATE {
                    return None;
                }
                let flags = r.u32(c + 0x34)?;
                let shown = r.u8(c + 0x3a)? == 2
                    && r.u16(c + 0x38)? == 0
                    && (flags & 2 != 0 || flags & 1 == 0);
                if r.ptr(e + 8)? != c {
                    return None;
                }
                return Some(shown);
            }
        }
    }
    Some(false)
}
// Distingue o motivo pelo qual a roda não está utilizável nesta amostra.
enum Radial {
    Shown,
    Hidden,
    Flag(usize),
}
fn radial(r: &impl Reader, b: usize) -> Result<Radial, ()> {
    for (k, f) in FLAGS.iter().enumerate() {
        if r.u8(b + f).ok_or(())? != 0 {
            return Ok(Radial::Flag(k));
        }
    }
    r.ptr(b + PLAYER).ok_or(())?;
    let mgr = r.ptr(b + HUD_MGR).ok_or(())?;
    let t = r.ptr(mgr + 0x20).ok_or(())?;
    let n = r.u16(mgr + 0x28).ok_or(())? as usize;
    if !(1..=4096).contains(&n) {
        return Err(());
    }
    let shown = visible(r, b, t, n, QUICK).ok_or(())?
        && !visible(r, b, t, n, PAUSE).ok_or(())?
        && !visible(r, b, t, n, SHOP).ok_or(())?;
    if r.ptr(b + HUD_MGR).ok_or(())? != mgr
        || r.ptr(mgr + 0x20).ok_or(())? != t
        || r.u16(mgr + 0x28).ok_or(())? as usize != n
    {
        return Err(());
    }
    Ok(if shown { Radial::Shown } else { Radial::Hidden })
}
// Registro do identificador no mapa global. Não significa que a aba esteja ativa.
fn find_binding(r: &impl Reader, b: usize) -> Option<usize> {
    let m = r.ptr(b + BINDINGS)?;
    let n = r.u32(m + 0x18)? as usize;
    if !(1..=1024).contains(&n) {
        return None;
    }
    let t = r.ptr(m + 0x20)?;
    for g in 0..n {
        let group = t + g * 0x190;
        let row = r.bytes::<0x190>(group)?;
        for k in 0..16 {
            let at = 0x10 + k * 0x18;
            if row[k] & 128 == 0 && row[at..at + 4] == ROOT.to_le_bytes() {
                return r.ptr(group + at + 8);
            }
        }
    }
    None
}
// Deslocamentos documentados pela VISE para o registro de threads da VM e
// pela implementação de resolução de objetos da UI do vi-body no título 1.0.2.1.
fn root_object(r: &impl Reader, b: usize, bind: usize) -> Option<usize> {
    let handle = r.u32(bind + 0x4c0)?;
    if handle & 0x8000_0000 == 0 {
        return None;
    }
    let kind = (handle & 15) as usize;
    let index = ((handle >> 4) & 0xffff) as usize;
    let mut node = r.ptr(b + 0x98c1980)?;
    for _ in 0..48 {
        let tls = node.checked_sub(0xb30)?;
        if let Some(ctx) = r.ptr(tls + 0x1470) {
            let t = ctx + 0x1590 + kind * 0x40;
            if let (Some(table), Some(stride @ 1..=64)) = (r.ptr(t), r.u32(t + 12)) {
                let raw = usize::from_le_bytes(r.bytes(table + index * stride as usize)?);
                let object = raw & 0x00ff_ffff_ffff_ffff;
                if (0x10000..0x800000000000).contains(&object) && r.u32(bind + 0x4c0)? == handle {
                    return Some(object);
                }
            }
        }
        let next = r.ptr(tls + 0xf40)?;
        if next == node {
            return None;
        };
        node = next;
    }
    None
}
// Inferência empírica em 1.0.2.1. Registro da segunda sessão, não uma API oficial.
// Sessão 06 (validacao/foco-1.txt): os mesmos cartões (índice 2 = boné, 6 = óculos)
// aparecem no grupo 4 com Jason e no grupo 1 com Lucia (role=2). Continua exigindo
// página, tipo, grupo e índice exatos, além do papel confirmado em leitura.hpp.
fn classify(page: u32, kind: u32, group: u32, index: u32) -> u32 {
    match (page, kind, group, index) {
        (1, 1, 4, 2) | (1, 1, 1, 2) => 1,
        (1, 1, 4, 6) | (1, 1, 1, 6) => 2,
        _ => 0,
    }
}
// Prefixo 4 seguido de página, tipo, grupo e cartão, cada byte limitado a 0xFF.
fn encode_reading(words: [u32; 4]) -> u64 {
    let mut reading = 4u64;
    for x in words {
        reading = (reading << 8) | u64::from(x.min(255));
    }
    reading
}
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
static PROBE: AtomicU64 = AtomicU64::new(0);
// Sete palavras de 32 bits lidas do objeto da roda, nas posições 0,4,...,24 de obj+0xfc.
static WORDS: [AtomicU32; 7] = [const { AtomicU32::new(0) }; 7];
#[no_mangle]
pub extern "C" fn roda_probe() -> u64 {
    PROBE.load(Ordering::Relaxed)
}
#[no_mangle]
pub extern "C" fn roda_probe_word(index: u32) -> u32 {
    WORDS
        .get(index as usize)
        .map(|w| w.load(Ordering::Relaxed))
        .unwrap_or(0)
}
static VISE_TITLE_BASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[no_mangle]
pub extern "C" fn roda_set_title_base(base: usize, vodka: u32) {
    VODKA.store(vodka != 0, Ordering::Release);
    VISE_TITLE_BASE.store(base, Ordering::Release);
}

static VODKA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn classify_for_runner(vodka: bool, page: u32, kind: u32, group: u32, index: u32) -> u32 {
    match (vodka, page, kind, group, index) {
        (true, 1, 1, 5, 2) => 1,
        (true, 1, 1, 5, 6) => 2,
        _ => classify(page, kind, group, index),
    }
}

fn focus() -> Option<u32> {
    PROBE.store(0, Ordering::Relaxed);
    for w in &WORDS {
        w.store(0, Ordering::Relaxed);
    }
    static BASE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let reported_base = VISE_TITLE_BASE.load(Ordering::Acquire);
    let b = if reported_base != 0 {
        reported_base
    } else if let Some(p) = BASE.get() {
        *p
    } else {
        let runner = unsafe { GetModuleHandleW(std::ptr::null()) };
        let known = identity(&Local, runner).is_some_and(|id| RUNNERS.contains(&id));
        let Some(p) = known.then(title).flatten() else {
            PROBE.store(P_GAME, Ordering::Relaxed);
            return None;
        };
        let _ = BASE.set(p);
        p
    };
    if identity(&Local, b) != Some(TITLE) {
        PROBE.store(P_GAME, Ordering::Relaxed);
        return None;
    }
    match radial(&Local, b) {
        Err(()) => {
            PROBE.store(P_RADIAL_ERR, Ordering::Relaxed);
            return None;
        }
        Ok(Radial::Hidden) => {
            PROBE.store(P_HIDDEN, Ordering::Relaxed);
            return None;
        }
        Ok(Radial::Flag(k)) => {
            PROBE.store(P_FLAG + k as u64, Ordering::Relaxed);
            return None;
        }
        Ok(Radial::Shown) => {}
    }
    PROBE.store(1, Ordering::Relaxed);
    let binding = find_binding(&Local, b)?;
    PROBE.store(2, Ordering::Relaxed);
    let obj = root_object(&Local, b, binding)?;
    PROBE.store(3, Ordering::Relaxed);
    let a = Local.bytes::<28>(obj + 0xfc)?;
    if root_object(&Local, b, binding)? != obj || Local.bytes::<28>(obj + 0xfc)? != a {
        return None;
    }
    let words: [u32; 7] =
        std::array::from_fn(|i| u32::from_le_bytes(a[i * 4..i * 4 + 4].try_into().unwrap()));
    for (i, w) in words.iter().enumerate() {
        WORDS[i].store(*w, Ordering::Relaxed);
    }
    let reading = encode_reading([words[2], words[5], words[6], words[0]]);
    PROBE.store(reading, Ordering::Relaxed);
    Some(classify_for_runner(reported_base != 0 && VODKA.load(Ordering::Acquire), words[2], words[5], words[6], words[0]))
}
#[no_mangle]
pub extern "C" fn roda_focus() -> u32 {
    focus().unwrap_or(0)
}
#[cfg(test)]
mod live_tests {
    use super::*;
    use std::collections::HashMap;
    struct Mem(HashMap<usize, u8>);
    impl Mem {
        fn new() -> Self {
            Self(HashMap::new())
        }
        fn put(&mut self, at: usize, bytes: &[u8]) {
            for (i, b) in bytes.iter().enumerate() {
                self.0.insert(at + i, *b);
            }
        }
        fn put_u8(&mut self, at: usize, v: u8) {
            self.put(at, &[v]);
        }
        fn put_u16(&mut self, at: usize, v: u16) {
            self.put(at, &v.to_le_bytes());
        }
        fn put_u32(&mut self, at: usize, v: u32) {
            self.put(at, &v.to_le_bytes());
        }
        fn put_u64(&mut self, at: usize, v: u64) {
            self.put(at, &v.to_le_bytes());
        }
    }
    impl Reader for Mem {
        fn bytes<const N: usize>(&self, p: usize) -> Option<[u8; N]> {
            let mut out = [0u8; N];
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = *self.0.get(&(p + i))?;
            }
            Some(out)
        }
    }
    const B: usize = 0x10_0000;
    const MGR: usize = 0x30_0000;
    const TABLE: usize = 0x40_0000;
    // (chave, visível) em ordem crescente de chave, como a busca binária exige.
    fn wheel(rows: &[(u32, bool)]) -> Mem {
        let mut m = Mem::new();
        for f in FLAGS {
            m.put_u8(B + f, 0);
        }
        m.put_u64(B + PLAYER, 0x50_0000);
        m.put_u64(B + HUD_MGR, MGR as u64);
        m.put_u64(MGR + 0x20, TABLE as u64);
        m.put_u16(MGR + 0x28, rows.len() as u16);
        for (i, &(key, shown)) in rows.iter().enumerate() {
            let e = TABLE + 16 * i;
            let c = 0x60_0000 + i * 0x100;
            let v = 0x70_0000 + i * 0x100;
            m.put_u32(e, key);
            m.put_u64(e + 8, c as u64);
            m.put_u64(c, v as u64);
            m.put_u64(v + 0x28, (B + STATE) as u64);
            m.put_u32(c + 0x34, if shown { 0 } else { 1 });
            m.put_u16(c + 0x38, 0);
            m.put_u8(c + 0x3a, 2);
        }
        m
    }
    fn radial_state(m: &Mem) -> Result<(bool, usize), ()> {
        match radial(m, B) {
            Ok(Radial::Shown) => Ok((true, 0)),
            Ok(Radial::Hidden) => Ok((false, 0)),
            Ok(Radial::Flag(k)) => Ok((false, k + 1)),
            Err(()) => Err(()),
        }
    }
    #[test]
    fn replay() {
        for (ms, page, kind, g, card, expected) in [
            (97871, 0, 3, 3, 2, 0),
            (103615, 1, 1, 4, 2, 1),
            (121246, 1, 1, 4, 6, 2),
            (176629, 0, 3, 3, 2, 0),
            (207633, 1, 1, 4, 2, 1),
            // Sessão 06 (validacao/foco-1.txt): cartões de Lucia (grupo 1).
            (400010302, 0, 1, 1, 2, 0),
            (401010102, 1, 1, 1, 2, 1),
            (401010106, 1, 1, 1, 6, 2),
            (400010306, 0, 1, 1, 6, 0),
        ] {
            assert_eq!(classify(page, kind, g, card), expected, "{ms}");
        }
        for group in [1, 4] {
            for other in [0, 1, 3, 4, 5, 7, 8, 255] {
                assert_eq!(classify(1, 1, group, other), 0)
            }
        }
        for group in [0, 2, 3, 5, 6] {
            for card in [2, 6] {
                assert_eq!(classify(1, 1, group, card), 0)
            }
        }
        for (page, kind) in [(0, 1), (1, 0), (2, 1), (1, 2)] {
            assert_eq!(classify(page, kind, 1, 2), 0);
            assert_eq!(classify(page, kind, 4, 6), 0);
        }
        assert_eq!(roda_focus(), 0);
        assert_eq!(roda_probe_word(7), 0);
    }
    #[test]
    fn probe_codes_fit_in_documented_ranges() {
        assert_eq!(encode_reading([1, 1, 4, 2]), 0x04_01_01_04_02);
        assert_eq!(encode_reading([1, 1, 4, 6]), 0x04_01_01_04_06);
        assert_eq!(encode_reading([1, 1, 1, 2]), 0x04_01_01_01_02);
        assert_eq!(encode_reading([1, 1, 1, 6]), 0x04_01_01_01_06);
        assert_eq!(encode_reading([0x1ff, 0x100, 4, 6]), 0x04_ff_ff_04_06);
        assert!((P_FLAG..P_FLAG + 4).all(|c| c < 0x100 && c > 4));
        for c in [P_GAME, P_FLAG, P_RADIAL_ERR, P_HIDDEN] {
            assert!(c >= 0x10 && c < 0x100, "{c:#x}");
        }
    }
    #[test]
    fn radial_distinguishes_flag_hidden_and_errors() {
        for k in 0..FLAGS.len() {
            let mut m = wheel(&[(QUICK, true)]);
            m.put_u8(B + FLAGS[k], 1);
            assert_eq!(radial_state(&m), Ok((false, k + 1)), "flag {k}");
        }
        assert_eq!(radial_state(&wheel(&[(QUICK, true)])), Ok((true, 0)));
        assert_eq!(radial_state(&wheel(&[(QUICK, false)])), Ok((false, 0)));
        assert_eq!(
            radial_state(&wheel(&[(QUICK, true), (SHOP, true)])),
            Ok((false, 0))
        );
        assert_eq!(
            radial_state(&wheel(&[(PAUSE, true), (QUICK, true)])),
            Ok((false, 0))
        );
        assert_eq!(
            radial_state(&wheel(&[(PAUSE, false), (QUICK, true), (SHOP, false)])),
            Ok((true, 0))
        );
        assert!(radial(&Mem::new(), B).is_err());
        let mut broken = wheel(&[(QUICK, true)]);
        broken.put_u64(B + HUD_MGR, 0);
        assert!(radial(&broken, B).is_err());
        let mut empty = wheel(&[(QUICK, true)]);
        empty.put_u16(MGR + 0x28, 0);
        assert!(radial(&empty, B).is_err());
    }
}

#[cfg(test)]
#[test]
fn vodka_group_is_port_specific() {
    for (card, slot) in [(2, 1), (6, 2)] {
        assert_eq!(classify_for_runner(true, 1, 1, 5, card), slot);
        assert_eq!(classify_for_runner(false, 1, 1, 5, card), 0);
        assert_eq!(classify_for_runner(false, 1, 1, 4, card), slot);
        assert_eq!(classify_for_runner(true, 0, 1, 5, card), 0);
    }
    assert_eq!(classify_for_runner(true, 1, 1, 5, 3), 0);
}
