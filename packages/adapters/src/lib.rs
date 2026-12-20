//! The compiler selects only reviewed releases from this fixed set.
pub struct Adapter {
    pub module: &'static str,
    pub package: &'static str,
    pub version: &'static str,
    pub checksum: &'static str,
}

pub const ADAPTERS: &[Adapter] = &[
    Adapter {
        module: "aiv/external/decimal",
        package: "decimal",
        version: "3.2.1",
        checksum: "d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75",
    },
    Adapter {
        module: "aiv/external/gleam_string",
        package: "gleam_stdlib",
        version: "0.65.0",
        checksum: "7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107",
    },
];

pub const BRIDGE: &str = include_str!("../aiv_bridge.erl");
pub const LINKER: &str = include_str!("../link.escript");
pub const INSTALL: &[u8] = include_bytes!("../install.sh");
