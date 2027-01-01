"""Write combined.docx: a chart as other programs leave them, with what Leaf has no option for.

Our own work, with invented data. Needs python-docx and openpyxl. Run it in this folder.
"""
import io

import docx
import openpyxl
from docx.opc.constants import RELATIONSHIP_TYPE
from docx.opc.packuri import PackURI
from docx.opc.part import Part
from docx.oxml import parse_xml

QUARTERS = ["First", "Second", "Third", "Fourth"]
SERIES = [("Visits", [320, 410, 380, 520]), ("Sales", [120, 180, 150, 240]), ("Target", [200, 250, 300, 350])]
COLORS = ["3584E4", "33D17A", "E66100"]

book = openpyxl.Workbook()
sheet = book.active
sheet.title = "Data"
sheet.append([None] + [name for name, _ in SERIES])
for i, quarter in enumerate(QUARTERS):
    sheet.append([quarter] + [values[i] for _, values in SERIES])
book.create_sheet("Notes")["A1"] = "Kept as it is"
workbook = io.BytesIO()
book.save(workbook)


def series(i):
    name, values = SERIES[i]
    column = "BCD"[i]
    fill = f'<a:solidFill><a:srgbClr val="{COLORS[i]}"/></a:solidFill>'
    look = f'<a:ln w="38100">{fill}<a:prstDash val="dash"/></a:ln>' if i == 2 else fill
    point = (
        '<c:dPt><c:idx val="3"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/>'
        '<c:spPr><a:solidFill><a:srgbClr val="C01C28"/></a:solidFill></c:spPr></c:dPt>'
    )
    categories = "".join(f'<c:pt idx="{n}"><c:v>{q}</c:v></c:pt>' for n, q in enumerate(QUARTERS))
    numbers = "".join(f'<c:pt idx="{n}"><c:v>{v}</c:v></c:pt>' for n, v in enumerate(values))
    return (
        f'<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:strRef><c:f>Data!${column}$1</c:f>'
        f'<c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>'
        f'<c:spPr>{look}</c:spPr>{point if i == 0 else ""}'
        f'<c:cat><c:strRef><c:f>Data!$A$2:$A$5</c:f><c:strCache><c:ptCount val="4"/>{categories}</c:strCache></c:strRef></c:cat>'
        f'<c:val><c:numRef><c:f>Data!${column}$2:${column}$5</c:f><c:numCache><c:formatCode>#,##0</c:formatCode>'
        f'<c:ptCount val="4"/>{numbers}</c:numCache></c:numRef></c:val></c:ser>'
    )


chart = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:roundedCorners val="1"/><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1600" b="1"/></a:pPr><a:r><a:rPr sz="1600" b="1"><a:solidFill><a:srgbClr val="613583"/></a:solidFill></a:rPr><a:t>Visits and sales</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{series(0)}{series(1)}<c:gapWidth val="60"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series(2)}<c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/><c:crosses val="autoZero"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="600"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines/><c:numFmt formatCode="#,##0" sourceLinked="0"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/><c:crosses val="autoZero"/></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend><c:plotVisOnly val="1"/></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"""

document = docx.Document()
document.add_paragraph("The year in figures.")
package = document.part.package
embedded = Part(
    PackURI("/word/embeddings/data.xlsx"),
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    workbook.getvalue(),
    package,
)
part = Part(
    PackURI("/word/charts/chart1.xml"),
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
    chart.encode(),
    package,
)
part.rels.get_or_add(RELATIONSHIP_TYPE.PACKAGE, embedded)
link = document.part.relate_to(part, RELATIONSHIP_TYPE.CHART)
document.add_paragraph().add_run()._r.append(
    parse_xml(
        '<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><wp:inline><wp:extent cx="5040000" cy="2880000"/><wp:docPr id="1" name="Chart 1"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="%s"/></a:graphicData></a:graphic></wp:inline></w:drawing>'
        % link
    )
)
document.save("combined.docx")
