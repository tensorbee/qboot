"""Deterministic, minimal OPC/WordprocessingML parser fixtures; no external tools."""
from pathlib import Path
import hashlib,json,zipfile,xml.etree.ElementTree as ET
HERE=Path(__file__).parent
W='http://schemas.openxmlformats.org/wordprocessingml/2006/main'
R='http://schemas.openxmlformats.org/officeDocument/2006/relationships'
P='http://schemas.openxmlformats.org/package/2006/relationships'
CT='http://schemas.openxmlformats.org/package/2006/content-types'
def package(name,table=False,revision=False,traversal=False):
 body='<word:p/><word:p><word:r><word:t xml:space="preserve">Café &amp; five steps. </word:t></word:r><word:r><word:footnoteReference word:id="2"/></word:r></word:p>'
 if table: body+='<word:tbl><word:tr><word:tc><word:p><word:r><word:t>Step</word:t></word:r></word:p></word:tc><word:tc><word:p><word:r><word:t>Pending</word:t></word:r></word:p></word:tc></word:tr></word:tbl>'
 if revision: body+='<word:p><word:ins word:id="1"><word:r><word:t>Unsettled inserted requirement.</word:t></word:r></word:ins></word:p>'
 body+='<word:sectPr><word:headerReference word:type="default" r:id="header"/></word:sectPr>'
 files={
 '[Content_Types].xml':f'<Types xmlns="{CT}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/></Types>',
 '_rels/.rels':f'<Relationships xmlns="{P}"><Relationship Id="main" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>',
 'word/document.xml':f'<word:document xmlns:word="{W}" xmlns:r="{R}"><word:body>{body}</word:body></word:document>',
 'word/_rels/document.xml.rels':f'<Relationships xmlns="{P}"><Relationship Id="header" Type="{R}/header" Target="header1.xml"/><Relationship Id="notes" Type="{R}/footnotes" Target="footnotes.xml"/></Relationships>',
 'word/header1.xml':f'<word:hdr xmlns:word="{W}"><word:p><word:r><word:t>Header context.</word:t></word:r></word:p></word:hdr>',
 'word/footnotes.xml':f'<word:footnotes xmlns:word="{W}"><word:footnote word:type="separator" word:id="-1"><word:p><word:r><word:separator/></word:r></word:p></word:footnote><word:footnote word:id="2"><word:p><word:r><word:t>Footnote requirement.</word:t></word:r></word:p></word:footnote></word:footnotes>',
 }
 if traversal:files['../outside.xml']='<not-safe/>'
 for text in files.values():ET.fromstring(text)
 with zipfile.ZipFile(HERE/name,'w') as z:
  for path,text in sorted(files.items()):
   info=zipfile.ZipInfo(path,(2026,1,1,0,0,0));info.create_system=3;info.external_attr=0o100644<<16;info.compress_type=zipfile.ZIP_DEFLATED
   z.writestr(info,text.encode())
 return files
files=package('simple.docx');package('table.docx',table=True);package('revision.docx',revision=True);package('traversal.docx',traversal=True)
main=ET.fromstring(files['word/document.xml']);paras=main.findall('.//{'+W+'}p')
assert len(paras)==2 and ''.join(paras[1].itertext())=='Café & five steps. '
notes=ET.fromstring(files['word/footnotes.xml']);assert len(notes.findall('.//{'+W+'}p'))==2

def variant(name,path,old,new):
 original={key:value.encode() for key,value in files.items()}
 original[path]=original[path].replace(old,new)
 with zipfile.ZipFile(HERE/name,'w') as z:
  for path,data in sorted(original.items()):
   info=zipfile.ZipInfo(path,(2026,1,1,0,0,0));info.create_system=3;info.external_attr=0o100644<<16;info.compress_type=zipfile.ZIP_DEFLATED;z.writestr(info,data)
variant('missing-header.docx','word/document.xml',b'r:id="header"',b'r:id="missing"')
variant('missing-note.docx','word/document.xml',b'word:footnoteReference word:id="2"',b'word:footnoteReference word:id="99"')
variant('wrong-main-root.docx','word/document.xml',b'word:document',b'word:hdr')
variant('wrong-main-type.docx','[Content_Types].xml',b'application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml',b'text/plain')
(HERE/'docx-manifest.json').write_text(json.dumps({'kind':'real generated OPC/WordprocessingML structural fixtures','oracle':'Python XML/ZIP validation','files':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(HERE.glob('*.docx'))}},indent=2)+'\n')
