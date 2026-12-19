use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use hok_core::{Camera, RenderSettings, Renderer};
use hok_format::{load_model_dir, write_png_rgba};
use hok_render_cpu::CpuRenderer;

#[derive(Parser)]
#[command(
    name = "hok-render",
    version,
    about = "Honor of Kings universal rendering core CLI"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show model manifest summary and bounds.
    Info { model: PathBuf },
    /// Render the model to a PNG with the CPU reference backend.
    Render {
        model: PathBuf,
        #[arg(short, long, default_value = "out.png")]
        output: PathBuf,
        #[arg(long, default_value_t = 720)]
        width: u32,
        #[arg(long, default_value_t = 1100)]
        height: u32,
        #[arg(long, default_value_t = 0.0)]
        yaw: f32,
        #[arg(long, default_value_t = -5.0)]
        pitch: f32,
        #[arg(long)]
        distance: Option<f32>,
        #[arg(long, default_value_t = 35.0)]
        fov: f32,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.cmd {
        Cmd::Info { model } => {
            let m = load_model_dir(&model)?;
            println!("name: {}", m.name);
            println!("meshes: {}", m.assets.meshes.len());
            println!("materials: {}", m.assets.materials.len());
            println!("textures: {}", m.assets.textures.len());
            let verts: usize = m.assets.meshes.iter().map(|x| x.vertices.len()).sum();
            let tris: usize = m.assets.meshes.iter().map(|x| x.triangle_count()).sum();
            println!("vertices: {verts}");
            println!("triangles: {tris}");
            if !m.bounds.is_empty() {
                let c = m.bounds.center();
                let s = m.bounds.size();
                println!("bounds-center: {:.4},{:.4},{:.4}", c.x, c.y, c.z);
                println!("bounds-size: {:.4},{:.4},{:.4}", s.x, s.y, s.z);
            }
        }
        Cmd::Render {
            model,
            output,
            width,
            height,
            yaw,
            pitch,
            distance,
            fov,
        } => {
            let m = load_model_dir(&model)?;
            if m.nodes.is_empty() {
                return Err("model has no meshes".into());
            }
            let center = m.bounds.center();
            let size = m.bounds.size();
            let aspect = width as f32 / height as f32;
            let fov_y = fov.to_radians();
            let tan_y = (fov_y * 0.5).tan();
            let tan_x = tan_y * aspect;
            let fit_h = (size.y * 0.5) / tan_y;
            let fit_w = (size.x * 0.5) / tan_x;
            let dist = distance.unwrap_or_else(|| fit_h.max(fit_w).max(size.z * 0.5) * 1.25);
            let mut scene = hok_core::Scene::default();
            scene.camera = Camera::orbit(center, dist, yaw, pitch, aspect);
            scene.camera.fov_y_deg = fov;
            scene.nodes = m.nodes.clone();
            let settings = RenderSettings {
                width,
                height,
                ..RenderSettings::default()
            };
            let mut renderer = CpuRenderer::new(width, height);
            let frame = renderer.render(&m, &scene, &settings)?;
            write_png_rgba(&output, frame.width, frame.height, &frame.rgba)?;
            println!(
                "rendered {} meshes -> {} ({}x{})",
                m.nodes.len(),
                output.display(),
                frame.width,
                frame.height
            );
        }
    }
    Ok(())
}
