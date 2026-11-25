"""
Generate modern monochrome Yap application icons and favicons.
Renders a sleek obsidian squircle with crisp pure-white soundwave bars.
Generates multi-resolution ICO, PNGs for Tauri, and web SVGs/favicons.
"""

import os
from PIL import Image, ImageDraw

def generate_base_icon(target_size=512, scale=4):
    size = target_size * scale
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Rounded squircle padding
    padding = int(size * 0.04)
    radius = int(size * 0.22)
    rect = [padding, padding, size - padding, size - padding]

    # Solid obsidian background
    draw.rounded_rectangle(rect, radius=radius, fill=(12, 13, 16, 255), outline=(39, 39, 42, 255), width=max(2, int(size * 0.015)))

    # Soundwave bars configuration (4 vertical pill bars)
    # Centered horizontally and vertically
    center_x = size / 2.0
    center_y = size / 2.0

    bar_width = int(size * 0.082)
    gap = int(size * 0.054)
    total_width = (4 * bar_width) + (3 * gap)
    start_x = center_x - (total_width / 2.0)

    # Heights relative to max height
    heights = [
        int(size * 0.26),  # Bar 1 (left)
        int(size * 0.46),  # Bar 2 (mid-left)
        int(size * 0.54),  # Bar 3 (mid-right)
        int(size * 0.34),  # Bar 4 (right)
    ]

    for i, h in enumerate(heights):
        bx = start_x + i * (bar_width + gap)
        by = center_y - (h / 2.0)
        bar_rect = [int(bx), int(by), int(bx + bar_width), int(by + h)]
        draw.rounded_rectangle(bar_rect, radius=bar_width // 2, fill=(255, 255, 255, 255))

    # Downscale to target_size using high-quality Lanczos resampling for perfect anti-aliasing
    final_img = img.resize((target_size, target_size), Image.Resampling.LANCZOS)
    return final_img

def main():
    os.makedirs("src-tauri/icons", exist_ok=True)
    os.makedirs("ui/public", exist_ok=True)

    print("Generating high-resolution Yap icons...")
    master_icon = generate_base_icon(target_size=512)

    # 1. Tauri PNG icons
    sizes = {
        "src-tauri/icons/32x32.png": 32,
        "src-tauri/icons/128x128.png": 128,
        "src-tauri/icons/128x128@2x.png": 256,
        "src-tauri/icons/icon.png": 512,
        "ui/public/icon.png": 512,
        "ui/public/favicon-32x32.png": 32,
        "ui/public/favicon-16x16.png": 16,
    }

    for path, sz in sizes.items():
        resized = master_icon.resize((sz, sz), Image.Resampling.LANCZOS)
        resized.save(path, "PNG")
        print(f"  [OK] Saved {path} ({sz}x{sz})")

    # 2. Multi-resolution Windows ICO containing 16, 24, 32, 48, 64, 128, 256
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master_icon.save("src-tauri/icons/icon.ico", format="ICO", sizes=ico_sizes)
    master_icon.save("ui/public/favicon.ico", format="ICO", sizes=[(16, 16), (32, 32), (48, 48)])
    print("  [OK] Saved src-tauri/icons/icon.ico (multi-res 16-256)")
    print("  [OK] Saved ui/public/favicon.ico")

    # 3. Scalable SVG Favicon for web browsers
    svg_content = '''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
  <rect width="92" height="92" x="4" y="4" rx="20" fill="#0c0d10" stroke="#27272a" stroke-width="2"/>
  <rect x="23" y="37" width="8.2" height="26" rx="4.1" fill="#ffffff"/>
  <rect x="36.6" y="27" width="8.2" height="46" rx="4.1" fill="#ffffff"/>
  <rect x="50.2" y="23" width="8.2" height="54" rx="4.1" fill="#ffffff"/>
  <rect x="63.8" y="33" width="8.2" height="34" rx="4.1" fill="#ffffff"/>
</svg>'''
    with open("ui/public/favicon.svg", "w", encoding="utf-8") as f:
        f.write(svg_content)
    print("  [OK] Saved ui/public/favicon.svg")

    print("All Yap icons generated successfully!")

if __name__ == "__main__":
    main()
