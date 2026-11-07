"""Deterministic text plus inline-image regression fixture (ReportLab/Pillow)."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
from reportlab.pdfgen import canvas
import hashlib,json
root=Path(__file__).parent
image=Image.new('RGB',(460,60),'white')
font=ImageFont.truetype(str(Path(__import__('reportlab').__file__).parent/'fonts/Vera.ttf'),22)
ImageDraw.Draw(image).text((10,15),'Raster-only requirement.',font=font,fill='black')
path=root/'text-inline-image.pdf'
c=canvas.Canvas(str(path),pagesize=(612,792),invariant=1,pageCompression=1)
c.setFont('Helvetica',16)
c.drawString(54,730,'Selectable requirement.')
c.drawInlineImage(image,54,620,width=460,height=60)
c.showPage();c.save()
from pypdf import PdfReader
page=PdfReader(path).pages[0]
assert '/XObject' not in page['/Resources']
assert b'BI' in page.get_contents().get_data()
assert 'Selectable requirement.' in page.extract_text()
manifest=root/'pdf-manifest.json'
data=json.loads(manifest.read_text())
data['inline_image_fixture']={'file':path.name,'sha256':hashlib.sha256(path.read_bytes()).hexdigest(),'oracle':'pypdf: selectable text, BI operator and no XObject resources'}
manifest.write_text(json.dumps(data,indent=2)+'\n')
