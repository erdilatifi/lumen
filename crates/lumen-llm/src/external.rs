pub struct ExternalProgram {
    pub id: &'static str,
    pub name: &'static str,
    pub enabled: bool,
}

pub const EXTERNAL_PROGRAMS: [ExternalProgram; 3] = [
    ExternalProgram {
        id: "claude-code",
        name: "Claude Code",
        enabled: false,
    },
    ExternalProgram {
        id: "antigravity",
        name: "Antigravity",
        enabled: false,
    },
    ExternalProgram {
        id: "grok",
        name: "Grok",
        enabled: false,
    },
];
