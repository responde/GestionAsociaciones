from PIL import Image, ImageDraw, ImageFont

def crear_logo(size=256):
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Fondo circular verde (naturaleza/campo de Tajuña)
    margen = size * 0.05
    d.ellipse([margen, margen, size - margen, size - margen],
              fill=(46, 125, 50, 255), outline=(27, 94, 32, 255),
              width=int(size * 0.03))

    # Casa (tejado + cuerpo)
    cx, cy = size * 0.5, size * 0.55
    w = size * 0.28
    # Tejado
    d.polygon([(cx, cy - w * 0.75), (cx - w, cy), (cx + w, cy)],
              fill=(255, 193, 7, 255))
    # Cuerpo casa
    d.rectangle([cx - w * 0.7, cy, cx + w * 0.7, cy + w * 0.9],
                fill=(255, 255, 255, 255))
    # Puerta
    d.rectangle([cx - w * 0.18, cy + w * 0.35, cx + w * 0.18, cy + w * 0.9],
                fill=(139, 69, 19, 255))

    # Texto "AV" (Asociación de Vecinos)
    try:
        font = ImageFont.truetype("arialbd.ttf", int(size * 0.14))
    except:
        font = ImageFont.load_default()
    texto = "AV"
    bbox = d.textbbox((0, 0), texto, font=font)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    d.text((size * 0.5 - tw / 2, size * 0.80 - th / 2), texto,
           fill=(255, 255, 255, 255), font=font)

    return img

# Generar y guardar .ico con múltiples tamaños
logo = crear_logo(256)
logo.save("loranca_vecinos.ico", format="ICO",
          sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("✅ loranca_vecinos.ico creado")