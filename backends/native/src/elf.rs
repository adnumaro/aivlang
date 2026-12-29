//! Write a static, little-endian Linux AArch64 image from resolved Aiv code.
//! The program headers are sufficient for execution. The trailing non-loaded
//! tables retain function names for disassembly and guest image inspection.

use std::collections::BTreeMap;

const PAGE: u64 = 0x10000;
pub(super) const TEXT: u64 = 0x210000;
const BASE: u64 = TEXT - PAGE;
const EHDR: usize = 64;
const PHDR: usize = 56;
const LOAD: u32 = 1;
const STACK: u32 = 0x6474e551;

pub(super) fn data_address(text_bytes: u64) -> u64 {
    TEXT + text_bytes.next_multiple_of(PAGE)
}

pub(super) fn bss_address(text_bytes: u64, data_bytes: u64) -> u64 {
    // Even a program without literals has a distinct read-only data page.
    data_address(text_bytes) + data_bytes.max(1).next_multiple_of(PAGE)
}

fn string(table: &mut Vec<u8>, name: &str) -> Result<u32, String> {
    if name.is_empty() || name.contains('\0') {
        return Err("Invalid ELF name".into());
    }
    let at = u32::try_from(table.len()).map_err(|_| "ELF string table too large")?;
    table.extend(name.as_bytes());
    table.push(0);
    Ok(at)
}

pub(super) fn executable(
    text: &[u8],
    data: &[u8],
    bss: u64,
    symbols: &BTreeMap<String, u64>,
) -> Result<Vec<u8>, String> {
    if text.is_empty() || !text.len().is_multiple_of(4) {
        return Err("Expected whole AArch64 instructions".into());
    }
    let entry = *symbols.get("_start").ok_or("Missing ELF entry point")?;
    let code = text.len() as u64;
    let literals = data.len() as u64;
    let ro = data_address(code);
    let heap = bss_address(code, literals);
    heap.checked_add(bss).ok_or("ELF address overflow")?;

    // Each LOAD has the same virtual-to-file displacement. No part of the
    // mutable arena is backed by bytes from the file or executable pages.
    let mut image = vec![0; usize::try_from(heap - BASE).map_err(|_| "ELF image too large")?];
    let code_at = (TEXT - BASE) as usize;
    let data_at = (ro - BASE) as usize;
    image[code_at..code_at + text.len()].copy_from_slice(text);
    image[data_at..data_at + data.len()].copy_from_slice(data);

    let symtab = image.len() as u64;
    let mut names = vec![0];
    image.extend([0; 24]); // STN_UNDEF
    for (name, &address) in symbols {
        if !(TEXT..TEXT + code).contains(&address) || !address.is_multiple_of(4) {
            return Err(format!("Invalid ELF function address for {name}"));
        }
        image.extend(string(&mut names, name)?.to_le_bytes());
        image.extend([0x12, 0, 1, 0]); // STB_GLOBAL | STT_FUNC, default visibility, .text
        image.extend(address.to_le_bytes());
        image.extend(0u64.to_le_bytes()); // unknown extent
    }
    let strtab = image.len() as u64;
    image.extend(names);
    let shstrtab = image.len() as u64;
    // Name, type, [flags, address, offset, length], link, info, alignment, entry width.
    let sections = [
        (
            ".text",
            1u32,
            [6, TEXT, TEXT - BASE, code],
            0u32,
            0u32,
            4u64,
            0u64,
        ),
        (".rodata", 1, [2, ro, ro - BASE, literals], 0, 0, 8, 0),
        (".bss", 8, [3, heap, heap - BASE, bss], 0, 0, 16, 0),
        (".symtab", 2, [0, 0, symtab, strtab - symtab], 5, 1, 8, 24),
        (".strtab", 3, [0, 0, strtab, shstrtab - strtab], 0, 0, 1, 0),
        (".shstrtab", 3, [0, 0, shstrtab, 0], 0, 0, 1, 0),
    ];
    let section_count = sections.len() + 1;
    let mut section_names = vec![0];
    let mut table = vec![0; 64]; // SHN_UNDEF
    for (name, kind, mut fields, link, info, align, size) in sections {
        table.extend(string(&mut section_names, name)?.to_le_bytes());
        if name == ".shstrtab" {
            fields[3] = section_names.len() as u64;
        }
        table.extend(kind.to_le_bytes());
        for v in fields {
            table.extend(v.to_le_bytes());
        }
        table.extend(link.to_le_bytes());
        table.extend(info.to_le_bytes());
        table.extend(align.to_le_bytes());
        table.extend(size.to_le_bytes());
    }
    image.extend(section_names);
    image.resize(image.len().next_multiple_of(8), 0);
    let section_at = image.len() as u64;
    image.extend(table);

    let headers = (EHDR + 5 * PHDR) as u64;
    let segments = [
        (LOAD, 4u32, BASE, headers, headers, PAGE),
        (LOAD, 5, TEXT, code, code, PAGE),
        (LOAD, 4, ro, literals.max(1), literals.max(1), PAGE),
        (LOAD, 6, heap, 0, bss, PAGE),
        (STACK, 6, 0, 0, 0, 16),
    ];
    let mut header = Vec::with_capacity(headers as usize);
    header.extend(b"\x7fELF\x02\x01\x01");
    header.resize(16, 0);
    header.extend(2u16.to_le_bytes()); // ET_EXEC
    header.extend(183u16.to_le_bytes()); // EM_AARCH64
    header.extend(1u32.to_le_bytes());
    header.extend(entry.to_le_bytes());
    header.extend((EHDR as u64).to_le_bytes());
    header.extend(section_at.to_le_bytes());
    header.extend(0u32.to_le_bytes());
    for v in [
        EHDR,
        PHDR,
        segments.len(),
        64,
        section_count,
        section_count - 1,
    ] {
        header.extend((v as u16).to_le_bytes());
    }
    for (kind, flags, addr, file, mem, align) in segments {
        header.extend(kind.to_le_bytes());
        header.extend(flags.to_le_bytes());
        let offset = if kind == LOAD { addr - BASE } else { 0 };
        for v in [offset, addr, addr, file, mem, align] {
            header.extend(v.to_le_bytes());
        }
    }
    image[..headers as usize].copy_from_slice(&header);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_image_separates_code_literals_and_unbacked_memory() {
        let symbols = BTreeMap::from([("_start".into(), TEXT + 4)]);
        let text = vec![0; PAGE as usize + 4];
        let image = executable(&text, b"abc", 134217744, &symbols).unwrap();
        let word = |at| u64::from_le_bytes(image[at..at + 8].try_into().unwrap());
        assert_eq!(word(24), TEXT + 4);
        for (i, flags) in [4, 5, 4, 6, 6].into_iter().enumerate() {
            let at = EHDR + i * PHDR;
            assert_eq!(word(at) >> 32, flags);
            assert_eq!(word(at + 8) % PAGE, word(at + 16) % PAGE);
        }
        let ro = EHDR + 2 * PHDR;
        let off = word(ro + 8) as usize;
        assert_eq!(&image[off..off + 3], b"abc");
        assert_eq!(word(ro + 16), TEXT + 2 * PAGE);
        assert_eq!(word(ro + PHDR + 16), TEXT + 3 * PAGE);
        assert_eq!(word(ro + PHDR + 32), 0);
        assert_eq!(word(ro + PHDR + 40), 134217744);
        assert!(image.len() < 5 * PAGE as usize);
        assert!(executable(&[0; 4], &[], 0, &symbols).is_err());
    }
}
