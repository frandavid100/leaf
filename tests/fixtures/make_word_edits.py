#!/usr/bin/env python3
"""Write word-edits.docx: a list from Word's own styles and one edit kept as several changes."""
import pathlib
import zipfile

MAIN = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PACKAGE = "http://schemas.openxmlformats.org/package/2006"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
WORD = "application/vnd.openxmlformats-officedocument.wordprocessingml"


def run(text, tag="t"):
    return f'<w:r><w:{tag} xml:space="preserve">{text}</w:{tag}></w:r>'


def change(kind, number, time, content=""):
    attributes = f'w:id="{number}" w:author="Reviewer" w:date="2026-12-28T{time}Z"'
    return f"<w:{kind} {attributes}>{content}</w:{kind}>"


def paragraph(content, style=""):
    style = f'<w:pPr><w:pStyle w:val="{style}"/></w:pPr>' if style else ""
    return f"<w:p>{style}{content}</w:p>"


def bullet_style(number):
    suffix = "" if number == 1 else str(number)
    name = f"List Bullet {suffix}".strip()
    return (
        f'<w:style w:type="paragraph" w:styleId="ListBullet{suffix}"><w:name w:val="{name}"/>'
        f'<w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:numId w:val="{number}"/></w:numPr>'
        "<w:contextualSpacing/></w:pPr></w:style>"
    )


def bullet_list(number):
    left = 360 * number
    return (
        f'<w:abstractNum w:abstractNumId="{number}"><w:multiLevelType w:val="singleLevel"/>'
        '<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/>'
        f'<w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>'
        "</w:abstractNum>"
    )


body = "".join(
    [
        paragraph(run("Primera prueba")),
        paragraph(run("Primero"), "ListBullet"),
        paragraph(run("Segundo"), "ListBullet"),
        paragraph(run("Segunda prueba")),
        paragraph(
            run("Cambia ")
            + change("ins", 1, "20:46:59", run("t"))
            + change("ins", 2, "20:47:00", run("odo"))
            + change("del", 3, "20:46:59", run("algo", "delText"))
            + run(" en esta frase.")
        ),
        paragraph(run("Tercera prueba")),
    ]
)
parts = {
    "[Content_Types].xml": f'{HEAD}<Types xmlns="{PACKAGE}/content-types">'
    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
    f'<Override PartName="/word/document.xml" ContentType="{WORD}.document.main+xml"/>'
    f'<Override PartName="/word/styles.xml" ContentType="{WORD}.styles+xml"/>'
    f'<Override PartName="/word/numbering.xml" ContentType="{WORD}.numbering+xml"/></Types>',
    "_rels/.rels": f'{HEAD}<Relationships xmlns="{PACKAGE}/relationships">'
    f'<Relationship Id="r1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>',
    "word/_rels/document.xml.rels": f'{HEAD}<Relationships xmlns="{PACKAGE}/relationships">'
    f'<Relationship Id="r1" Type="{OFFICE}/styles" Target="styles.xml"/>'
    f'<Relationship Id="r2" Type="{OFFICE}/numbering" Target="numbering.xml"/></Relationships>',
    "word/document.xml": f'{HEAD}<w:document xmlns:w="{MAIN}"><w:body>{body}</w:body></w:document>',
    "word/styles.xml": f'{HEAD}<w:styles xmlns:w="{MAIN}"><w:style w:type="paragraph" '
    'w:default="1" w:styleId="Normal"><w:name w:val="Normal"/>'
    '<w:pPr><w:spacing w:after="120"/></w:pPr></w:style>'
    f"{bullet_style(1)}{bullet_style(2)}</w:styles>",
    "word/numbering.xml": f'{HEAD}<w:numbering xmlns:w="{MAIN}">{bullet_list(1)}{bullet_list(2)}'
    + "".join(f'<w:num w:numId="{n}"><w:abstractNumId w:val="{n}"/></w:num>' for n in (1, 2))
    + "</w:numbering>",
}
target = pathlib.Path(__file__).with_name("word-edits.docx")
with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
    for name, content in parts.items():
        archive.writestr(zipfile.ZipInfo(name, (2026, 12, 28, 0, 0, 0)), content)
