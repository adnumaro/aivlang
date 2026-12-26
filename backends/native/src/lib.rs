//! Linux AArch64 machine code and ELF layout for the Aiv compiler.

mod elf;
mod encode;
mod layout;

/// Assemble the Kit's internal instruction stream into a static Linux AArch64 ELF image.
/// The input is trusted compiler output using a closed instruction vocabulary.
pub fn assemble(source: &str) -> Result<Vec<u8>, String> {
    layout::assemble(source)
}

#[cfg(test)]
mod tests {
    use super::assemble;

    const PROGRAM: &str = r#"
.section .bss.machine,"aw",@nobits
aiv_stack: .skip 16
.section .text.start,"ax",@progbits
_start:
bl greet
.section .text.greet,"ax",@progbits
greet:
adrp x0,.L1
add x0,x0,:lo12:.L1
ret
.section .rodata..L1,"a",@progbits
.L1: .quad 3
.byte 65,105,118,0
"#;

    #[test]
    fn only_reachable_code_and_literals_change_the_image() {
        let image = assemble(PROGRAM).unwrap();
        assert_eq!(&image[..6], b"\x7fELF\x02\x01");
        assert!(image.windows(4).any(|bytes| bytes == b"Aiv\0"));
        let extra = r#"
.section .text.unused,"ax",@progbits
unused:
adrp x0,.L2
ret
.section .rodata..L2,"a",@progbits
.L2: .quad 1
.byte 88,0
"#;
        assert_eq!(assemble(&format!("{PROGRAM}{extra}")).unwrap(), image);
    }

    #[test]
    fn unresolved_calls_and_literal_pools_fail_before_encoding() {
        for (reference, replacement, section) in [
            ("bl greet", "bl absent", ".text.absent"),
            ("adrp x0,.L1", "adrp x0,.L2", ".rodata..L2"),
        ] {
            let source = PROGRAM.replace(reference, replacement);
            assert_eq!(assemble(&source).unwrap_err(), format!("Missing {section}"));
        }
    }

    #[test]
    fn a_function_too_large_for_its_branches_is_named() {
        let large = |name: &str, count: usize| {
            let body = "ret\n".repeat(count);
            PROGRAM.replace("greet", name).replace(
                "ret\n.section .rodata",
                &format!("cbz x0,.L9\n{body}.L9:\nret\n.section .rodata"),
            )
        };
        assert!(assemble(&large("aiv_11_shop$ticket_price", 1000)).is_ok());
        assert_eq!(
            assemble(&large("aiv_11_shop$ticket_price", 1 << 18)).unwrap_err(),
            "The function shop/ticket.price has more than 1 MiB of code, and a condition cannot skip more than that on ARM64. Divide it into smaller functions."
        );
    }
}
