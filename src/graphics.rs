//! Whether there is a graphics card to draw with.
use std::path::Path;

/// Whether the system offers a graphics card, under `dev` (`/dev`) and `sys` (`/sys`). Without
/// one, OpenGL runs on the processor: loading it takes 80 MB or more, and it draws pages slower
/// than GTK does by itself.
pub fn has_card(dev: &Path, sys: &Path) -> bool {
    // The drivers that don't use the kernel's common interface.
    let own = [
        "nvidiactl",
        "nvidia0",
        "dxg",
        "kgsl-3d0",
        "mali0",
        "pvr_sync",
    ];
    own.iter().any(|name| dev.join(name).exists()) || common_card(dev, sys)
}

fn common_card(dev: &Path, sys: &Path) -> bool {
    let Ok(nodes) = std::fs::read_dir(dev.join("dri")) else {
        return false;
    };
    nodes
        .flatten()
        .filter(|node| node.file_name().to_string_lossy().starts_with("renderD"))
        .any(|node| {
            let device = sys.join("class/drm").join(node.file_name()).join("device");
            let driver = std::fs::read_link(device.join("driver")).unwrap_or_default();
            !driver.to_string_lossy().contains("virtio") || virtual_card_draws(sys)
        })
}

/// A virtual machine's screen looks like a card even when the host lends it none: the first of
/// its features says so.
fn virtual_card_draws(sys: &Path) -> bool {
    let Ok(cards) = std::fs::read_dir(sys.join("bus/virtio/drivers/virtio_gpu")) else {
        return true;
    };
    let features: Vec<String> = cards
        .flatten()
        .filter_map(|card| std::fs::read_to_string(card.path().join("features")).ok())
        .collect();
    features.is_empty() || features.iter().any(|f| f.starts_with('1'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_screen_without_acceleration_is_no_card() {
        let root = std::env::temp_dir().join(format!("leaf-graphics-{}", std::process::id()));
        let (dev, sys) = (root.join("dev"), root.join("sys"));
        std::fs::create_dir_all(dev.join("dri")).unwrap();
        std::fs::write(dev.join("dri/card0"), "").unwrap();
        assert!(!has_card(&dev, &sys), "a screen alone does not draw");
        std::fs::write(dev.join("dri/renderD128"), "").unwrap();
        assert!(has_card(&dev, &sys), "a card of an unknown kind counts");

        #[cfg(unix)]
        {
            let card = sys.join("bus/virtio/drivers/virtio_gpu/virtio0");
            std::fs::create_dir_all(&card).unwrap();
            let device = sys.join("class/drm/renderD128/device");
            std::fs::create_dir_all(&device).unwrap();
            std::os::unix::fs::symlink("../drivers/virtio-pci", device.join("driver")).unwrap();
            for (features, draws) in [("0110", false), ("1110", true)] {
                std::fs::write(card.join("features"), features).unwrap();
                assert_eq!(has_card(&dev, &sys), draws, "{features}");
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
