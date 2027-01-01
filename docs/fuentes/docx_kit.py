"""Generador sencillo de documentos .docx (WordprocessingML) sin dependencias.

Suficiente para los manuales del proyecto: títulos, párrafos, viñetas y tablas.
"""

import zipfile
from xml.sax.saxutils import escape

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"

CONTENT_TYPES = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
</Types>"""

ROOT_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
</Relationships>"""

DOC_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
</Relationships>"""

SETTINGS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="%s"><w:zoom w:percent="100"/><w:defaultTabStop w:val="708"/></w:settings>""" % W

NUMBERING = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="%s">
<w:abstractNum w:abstractNumId="0">
<w:multiLevelType w:val="hybridMultilevel"/>
<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#8226;"/>
<w:lvlJc w:val="left"/><w:pPr><w:ind w:left="360" w:hanging="360"/></w:pPr>
<w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:hint="default"/></w:rPr></w:lvl>
<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#9702;"/>
<w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
<w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:hint="default"/></w:rPr></w:lvl>
</w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>""" % W

STYLES = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="%s">
<w:docDefaults><w:rPrDefault><w:rPr>
<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/>
</w:rPr></w:rPrDefault>
<w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:spacing w:after="60"/><w:color w:val="1F4E79"/></w:pPr>
<w:rPr><w:b/><w:sz w:val="44"/><w:szCs w:val="44"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:spacing w:after="320"/><w:color w:val="4472C4"/></w:pPr>
<w:rPr><w:i/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="0"/><w:color w:val="1F4E79"/></w:pPr>
<w:rPr><w:b/><w:sz w:val="30"/><w:szCs w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:keepNext/><w:spacing w:before="220" w:after="100"/><w:outlineLvl w:val="1"/><w:color w:val="2E5C8A"/></w:pPr>
<w:rPr><w:b/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:keepNext/><w:spacing w:before="180" w:after="80"/><w:outlineLvl w:val="2"/><w:color w:val="404040"/></w:pPr>
<w:rPr><w:b/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/>
<w:pPr><w:spacing w:after="60"/><w:ind w:left="360"/></w:pPr><w:rPr/></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:qFormat/>
<w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:ind w:left="240"/><w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/></w:pPr>
<w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="18"/><w:szCs w:val="18"/></w:rPr></w:style>
<w:style w:type="table" w:styleId="Tabla"><w:name w:val="Tabla"/><w:tblPr>
<w:tblStyle w:val="Tabla"/><w:tblW w:w="0" w:type="auto"/>
<w:tblBorders>
<w:top w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:left w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:bottom w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:right w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:insideH w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:insideV w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
</w:tblBorders>
<w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="100" w:type="dxa"/>
<w:bottom w:w="60" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar>
</w:tblPr><w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="DEEAF6"/></w:tcPr></w:tblStylePr></w:style>
</w:styles>""" % W

SECT_PR = (
    '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>'
    '<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" '
    'w:header="720" w:footer="720" w:gutter="0"/></w:sectPr>'
)


def _runs(texto, negrita=False):
    """Un párrafo admite **negrita**; las `comillas de respaldo` se quitan."""
    partes = []
    for i, trozo in enumerate(texto.split("**")):
        if not trozo:
            continue
        b = negrita or (i % 2 == 1)
        negrita_xml = "<w:b/>" if b else ""
        partes.append(
            '<w:r><w:rPr>%s</w:rPr><w:t xml:space="preserve">%s</w:t></w:r>'
            % (negrita_xml, escape(trozo.replace("`", "")))
        )
    return "".join(partes)


def parrafo(texto, estilo=None, vineta=False):
    ppr = []
    if estilo:
        ppr.append('<w:pStyle w:val="%s"/>' % estilo)
    if vineta:
        ppr.append('<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>')
        ppr.append('<w:pStyle w:val="ListParagraph"/>')
    extra = "".join(ppr)
    return "<w:p>%s%s</w:p>" % (
        "<w:pPr>%s</w:pPr>" % extra if extra else "",
        _runs(texto),
    )


def tabla(filas, anchos=None):
    """filas[0] es la cabecera. `anchos` en octavos de punto (suma ~9360)."""
    columnas = len(filas[0])
    if anchos is None:
        ancho = 9360 // columnas
        anchos = [ancho] * columnas
    rejilla = "<w:tblGrid>%s</w:tblGrid>" % "".join(
        '<w:gridCol w:w="%d"/>' % a for a in anchos
    )
    filas_xml = []
    for i, fila in enumerate(filas):
        celdas = []
        for c, texto in enumerate(fila):
            celdas.append(
                "<w:tc><w:tcPr><w:tcW w:w=\"%d\" w:type=\"dxa\"/></w:tcPr>%s</w:tc>"
                % (anchos[c], parrafo(texto))
            )
        marcas = ""
        if i == 0:
            marcas = "<w:trPr><w:tblHeader/><w:keepNext/></w:trPr>"
        filas_xml.append("<w:tr>%s%s</w:tr>" % (marcas, "".join(celdas)))
    return (
        '<w:tbl><w:tblPr><w:tblStyle w:val="Tabla"/><w:tblW w:w="9360" w:type="dxa"/>'
        "<w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" "
        "w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr>%s%s</w:tbl>"
        % (rejilla, "".join(filas_xml))
    )


def documento(bloques, titulo, ruta_destino, autor="Gestor de Asoci\u00f3n"):
    """`bloques` es una lista de tuplas (tipo, contenido)."""
    cuerpo = []
    for tipo, contenido in bloques:
        if tipo == "title":
            cuerpo.append(parrafo(contenido, estilo="Title"))
        elif tipo == "sub":
            cuerpo.append(parrafo(contenido, estilo="Subtitle"))
        elif tipo == "h1":
            cuerpo.append(parrafo(contenido, estilo="Heading1"))
        elif tipo == "h2":
            cuerpo.append(parrafo(contenido, estilo="Heading2"))
        elif tipo == "h3":
            cuerpo.append(parrafo(contenido, estilo="Heading3"))
        elif tipo == "p":
            cuerpo.append(parrafo(contenido))
        elif tipo == "b":
            cuerpo.append(parrafo(contenido, vineta=True))
        elif tipo == "code":
            lineas = contenido.split("\n")
            total = len(lineas)
            for i, linea in enumerate(lineas):
                ppr = '<w:pStyle w:val="Code"/>'
                if i == 0:
                    ppr += "<w:keepNext/>"
                elif i == total - 1:
                    ppr += "<w:keepLines/>"
                cuerpo.append(
                    "<w:p><w:pPr>%s</w:pPr>%s</w:p>"
                    % (ppr, _runs(linea if linea.strip() else " ", negrita=False) or "")
                )
        elif tipo == "table":
            # `contenido` puede ser la lista de filas o una tabla ya construida.
            cuerpo.append(
                tabla(contenido) if not isinstance(contenido, str) else contenido
            )
            # Un párrafo vacío después de la tabla para que Word no la fusione.
            cuerpo.append(parrafo(""))
        else:
            raise ValueError("tipo de bloque desconocido: %r" % tipo)

    document = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<w:document xmlns:w="%s"><w:body>%s%s</w:body></w:document>'
        % (W, "".join(cuerpo), SECT_PR)
    )

    core = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
        'xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" '
        'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">'
        "<dc:title>%s</dc:title><dc:creator>%s</dc:creator><cp:lastModifiedBy>%s</cp:lastModifiedBy>"
        '<dcterms:created xsi:type="dcterms:W3CDTF">2026-01-01T00:00:00Z</dcterms:created>'
        '<dcterms:modified xsi:type="dcterms:W3CDTF">2027-01-01T00:00:00Z</dcterms:modified>'
        "</cp:coreProperties>"
        % (escape(titulo), escape(autor), escape(autor))
    )
    app = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">'
        "<Application>Gestor de Asoci\u00f3n</Application></Properties>"
    )

    partes = {
        "[Content_Types].xml": CONTENT_TYPES,
        "_rels/.rels": ROOT_RELS,
        "word/document.xml": document,
        "word/_rels/document.xml.rels": DOC_RELS,
        "word/styles.xml": STYLES,
        "word/numbering.xml": NUMBERING,
        "word/settings.xml": SETTINGS,
        "docProps/core.xml": core,
        "docProps/app.xml": app,
    }
    # Fechas fijas en las entradas del ZIP: así regenerar el manual sin cambiar
    # el texto no produce diferencias sueltas en git.
    with zipfile.ZipFile(ruta_destino, "w", zipfile.ZIP_DEFLATED) as z:
        for nombre, contenido in partes.items():
            info = zipfile.ZipInfo(nombre, date_time=(2027, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o600 << 16
            z.writestr(info, contenido.encode("utf-8"))
    return ruta_destino


def leer_parrafos(ruta):
    """Devuelve los párrafos del cuerpo de un .docx, en orden, con su texto."""
    from xml.etree import ElementTree as ET

    NS = {"w": W}
    raiz = ET.fromstring(zipfile.ZipFile(ruta).read("word/document.xml"))
    cuerpo = raiz.find("w:body", NS)
    salida = []
    for bloque in cuerpo:
        etiqueta = bloque.tag.split("}")[1]
        if etiqueta == "p":
            vineta = bloque.find("w:pPr/w:numPr", NS) is not None
            texto = "".join(t.text or "" for t in bloque.iter("{%s}t" % W))
            salida.append(("p", vineta, texto))
        elif etiqueta == "tbl":
            salida.append(("tbl", False, ""))
    return salida
