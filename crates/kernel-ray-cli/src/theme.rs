use kernel_ray_core::model::{EpistemicTag, FdTargetKind};
use kernel_ray_core::CheckSeverity;
use owo_colors::{OwoColorize, Rgb, Stream::Stdout, Style};

/// Vibrant observability color palette for `kray` terminal output.
pub mod palette {
    use owo_colors::Rgb;

    pub const BRAND_CYAN: Rgb = Rgb(56, 189, 248);
    pub const BRAND_PURPLE: Rgb = Rgb(192, 132, 252);
    pub const OBSERVED_GREEN: Rgb = Rgb(52, 211, 153);
    pub const INFERRED_AMBER: Rgb = Rgb(251, 191, 36);
    pub const EXPLAINED_VIOLET: Rgb = Rgb(167, 139, 250);
    pub const ERROR_CORAL: Rgb = Rgb(248, 113, 113);
    pub const FILE_TEAL: Rgb = Rgb(45, 212, 191);
    pub const SOCKET_BLUE: Rgb = Rgb(96, 165, 250);
    pub const PIPE_GOLD: Rgb = Rgb(250, 204, 21);
    pub const PROCESS_PINK: Rgb = Rgb(244, 114, 182);
    pub const MUTED_SLATE: Rgb = Rgb(148, 163, 184);
}

fn badge_pill(label: &str, bg: Rgb) -> String {
    let style = Style::new().on_color(bg).black().bold();
    format!("{}", label.if_supports_color(Stdout, |t| t.style(style)))
}

/// Renders a colored pill badge for an [`EpistemicTag`].
#[must_use]
pub fn format_epistemic_badge(tag: EpistemicTag) -> String {
    match tag {
        EpistemicTag::Observed => badge_pill(" OBSERVED ", palette::OBSERVED_GREEN),
        EpistemicTag::Inferred => badge_pill(" INFERRED ", palette::INFERRED_AMBER),
        EpistemicTag::Explained => badge_pill(" EXPLAINED ", palette::EXPLAINED_VIOLET),
    }
}

/// Renders a colored status tag for a [`CheckSeverity`].
#[must_use]
pub fn format_check_badge(severity: CheckSeverity) -> String {
    match severity {
        CheckSeverity::Ok => badge_pill(" OK ", palette::OBSERVED_GREEN),
        CheckSeverity::Warn => badge_pill(" WARN ", palette::INFERRED_AMBER),
        CheckSeverity::Fail => badge_pill(" FAIL ", palette::ERROR_CORAL),
    }
}

/// Picks a semantic RGB color for a file descriptor target category.
#[must_use]
pub const fn fd_kind_color(kind: FdTargetKind) -> Rgb {
    match kind {
        FdTargetKind::File | FdTargetKind::Directory => palette::FILE_TEAL,
        FdTargetKind::Pipe => palette::PIPE_GOLD,
        FdTargetKind::Socket => palette::SOCKET_BLUE,
        FdTargetKind::Device | FdTargetKind::AnonInode => palette::BRAND_PURPLE,
        FdTargetKind::StandardStream => palette::OBSERVED_GREEN,
        FdTargetKind::Unknown => palette::MUTED_SLATE,
    }
}

/// Colorizes a string using `color` only when stdout supports colors.
#[must_use]
pub fn paint(text: &str, color: Rgb) -> String {
    let style = Style::new().color(color);
    format!("{}", text.if_supports_color(Stdout, |t| t.style(style)))
}

/// Colorizes a bold string using `color` only when stdout supports colors.
#[must_use]
pub fn paint_bold(text: &str, color: Rgb) -> String {
    let style = Style::new().color(color).bold();
    format!("{}", text.if_supports_color(Stdout, |t| t.style(style)))
}

#[cfg(test)]
mod tests {
    use kernel_ray_core::model::{EpistemicTag, FdTargetKind};

    use super::{fd_kind_color, format_epistemic_badge, palette};

    #[test]
    fn badges_preserve_readable_labels_and_distinct_fd_colors() {
        assert!(format_epistemic_badge(EpistemicTag::Observed).contains("OBSERVED"));
        assert!(format_epistemic_badge(EpistemicTag::Inferred).contains("INFERRED"));
        assert!(format_epistemic_badge(EpistemicTag::Explained).contains("EXPLAINED"));
        assert_eq!(fd_kind_color(FdTargetKind::Pipe), palette::PIPE_GOLD);
        assert_eq!(fd_kind_color(FdTargetKind::Socket), palette::SOCKET_BLUE);
    }
}
