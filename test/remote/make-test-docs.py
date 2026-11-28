"""Writes the .docx files test/remote/addintest.ps1 opens in Word.

    python make-test-docs.py <out-dir> <typos.txt> [long.txt]

  noproof.docx  Thaana lines (with typos) marked "Do not check spelling", plus an
                English line also marked so (the add-in must leave it alone)
  hidden.docx   the same text, checkable, with "Hide spelling errors" set
  tracked.docx  like noproof.docx, with Track Changes on
  thikijehi.docx  dotted-letter (thikijehi) spellings, checkable: slips to be flagged
                and correct spellings to be accepted
  long.docx     (optional) every line of long.txt as Thaana marked "Do not check spelling"
"""
import sys
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
CT = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
</Types>"""
RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""
DOC_RELS = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>
</Relationships>"""


def para(text: str, thaana: bool, noproof: bool) -> str:
    np = "<w:noProof/>" if noproof else ""
    if thaana:
        return f'<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/>{np}<w:lang w:bidi="dv-MV"/></w:rPr><w:t xml:space="preserve">{escape(text)}</w:t></w:r></w:p>'
    return f'<w:p><w:r><w:rPr>{np}<w:lang w:val="en-US"/></w:rPr><w:t xml:space="preserve">{escape(text)}</w:t></w:r></w:p>'


def write(path: Path, paras: list[str], settings: str = "") -> None:
    doc = f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{"".join(paras)}<w:sectPr/></w:body></w:document>'
    st = f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {W}>{settings}</w:settings>'
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", CT)
        z.writestr("_rels/.rels", RELS)
        z.writestr("word/_rels/document.xml.rels", DOC_RELS)
        z.writestr("word/document.xml", doc)
        z.writestr("word/settings.xml", st)


def main() -> None:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    lines = [l.strip() for l in Path(sys.argv[2]).read_text(encoding="utf-8").splitlines() if l.strip()]
    english = "An English line with a tpyo."
    noproof = [para(l, True, True) for l in lines] + [para(english, False, True)]
    write(out / "noproof.docx", noproof)
    write(out / "hidden.docx", [para(l, True, False) for l in lines] + [para(english, False, False)], "<w:hideSpellingErrors/>")
    write(out / "tracked.docx", noproof, "<w:trackRevisions/>")
    thikijehi = [
        "ފާހަގަ ކުރަންވީ: ޤާނުނު، ހައްޤު، ޙައްގު، އިސްލާޙު، ޤާނޫނ",
        "ރަނގަޅު: ޤާނޫނު، ގާނޫނު، ޙައްޤު، ހައްގު، މަޖްލިސް، މަޢުލޫމާތު، ޝަޢުޤުވެރިކަން",
    ]
    write(out / "thikijehi.docx", [para(l, True, False) for l in thikijehi])
    if len(sys.argv) > 3:
        long_lines = [l.strip() for l in Path(sys.argv[3]).read_text(encoding="utf-8").splitlines() if l.strip()]
        write(out / "long.docx", [para(l, True, True) for l in long_lines])


if __name__ == "__main__":
    main()
