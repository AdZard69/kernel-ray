use kernel_ray_cli::theme::{paint_bold, palette};

fn main() {
    println!(
        "{} {}",
        paint_bold("kernel-ray", palette::BRAND_CYAN),
        env!("CARGO_PKG_VERSION")
    );
}
