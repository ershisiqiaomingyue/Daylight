use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut data = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        0x200001,
        0,
        16384,
        0,
        0,
        0,
        0,
    ] {
        data.extend(n.to_le_bytes())
    }
    for y in (0..64).rev() {
        for x in 0..64 {
            let mut sum = [0u32; 4];
            for dy in 0..4 {
                for dx in 0..4 {
                    let a = x as f32 + dx as f32 / 4. - 32.;
                    let b = y as f32 + dy as f32 / 4. - 32.;
                    if a * a + b * b > 30. * 30. {
                        continue;
                    }
                    let rgb = if a + b * 0.43 < 0. {
                        [255, 177, 74]
                    } else {
                        [52, 65, 129]
                    };
                    let light = (a + 9.).powi(2) + (b + 4.).powi(2) < 13. * 13.;
                    let crescent = (a - 6.).powi(2) + (b + 2.).powi(2) < 17. * 17.
                        && (a - 1.).powi(2) + (b + 7.).powi(2) > 15. * 15.;
                    let col = if light || crescent {
                        [255, 249, 215]
                    } else {
                        rgb
                    };
                    for k in 0..3 {
                        sum[k] += col[2 - k]
                    }
                    sum[3] += 1;
                }
            }
            for c in &sum[..3] {
                data.push((c / sum[3].max(1)) as u8)
            }
            data.push((sum[3] * 255 / 16) as u8);
        }
    }
    data.extend([0u8; 512]);
    fs::write(out.join("daylight.ico"), data).unwrap();
    fs::write(out.join("icon.rc"), "1 ICON \"daylight.ico\"\n").unwrap();
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = fs::read_dir(kits)
        .unwrap()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap();
    assert!(
        Command::new(rc)
            .current_dir(&out)
            .args(["/nologo", "icon.rc"])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", out.join("icon.res").display());
}
