from PIL import Image, ImageChops, ImageDraw
from pathlib import Path
import subprocess, json, io, sys
base=Path(__file__).resolve().parent
root=base.parents[2]
assert len(sys.argv)==2
out=base/sys.argv[1]
out.mkdir(exist_ok=False)
received=sorted((root/'app/test-results').glob('**/*-actual.png'))
changed=['app/e2e/__screenshots__/sources.spec.ts/'+p.name.replace('-actual.png','.png') for p in received]
assert 0<len(changed)<=20, changed
assert len(changed)==len(set(changed))
actual_paths=dict(zip(changed,received))
rows=[];panels=[]
for path in changed:
 before=subprocess.check_output(['git','show','HEAD:'+path],cwd=root)
 after=actual_paths[path].read_bytes()
 expected=Image.open(io.BytesIO(before)).convert('RGB')
 actual=Image.open(io.BytesIO(after)).convert('RGB')
 assert expected.size==actual.size
 delta=ImageChops.difference(expected,actual);box=delta.getbbox();assert box
 bands=[]
 for y in range(expected.height):
  if delta.crop((0,y,expected.width,y+1)).getbbox():
   if bands and y-bands[-1][1]<9:bands[-1][1]=y
   else:bands.append([y,y])
 name=Path(path).stem
 rows.append({'path':path,'size':list(expected.size),'changed_bbox':list(box),'changed_row_bands':bands})
 retained=out/'reviewed-source-images';retained.mkdir(exist_ok=True)
 (retained/(name+'-expected.png')).write_bytes(before)
 (retained/(name+'-actual.png')).write_bytes(after)
 delta.save(retained/(name+'-rgb-difference.png'))
 height=sum(end-start+35 for start,end in bands)+24
 panel=Image.new('RGB',(1900,height),'white');draw=ImageDraw.Draw(panel)
 draw.text((8,3),name+' | expected / actual / RGB difference',fill='black');cursor=24
 for start,end in bands:
  band=delta.crop((0,start,expected.width,end+1)).getbbox()
  x0=max(0,band[0]-12);x1=min(expected.width,band[2]+12);y0=max(0,start-5);y1=min(expected.height,end+6)
  assert x1-x0<630
  for n,im in enumerate([expected,actual,delta]):panel.paste(im.crop((x0,y0,x1,y1)),(n*630,cursor))
  draw.text((8,cursor+y1-y0+1),f'x={x0}..{x1}, y={y0}..{y1}',fill='black');cursor+=end-start+35
 panels.append(panel)
for i in range(0,len(panels),6):
 selected=panels[i:i+6];sheet=Image.new('RGB',(1900,sum(im.height+12 for im in selected)),'#cccccc');y=0
 for im in selected:sheet.paste(im,(0,y));y+=im.height+12
 sheet.save(out/f'source-baseline-contact-{i//6+1}.png')
(out/'source-baseline-pixel-audit.json').write_text(json.dumps({'comparison':'Exact RGB comparison to Git HEAD; all original bytes retained. Diagnostic crops do not change assertions, masks or tolerances.','images':rows},indent=2)+'\n')
print(json.dumps({'changed_images':len(rows),'review_sheets':(len(panels)+5)//6,'changed_row_bands':sum(len(r['changed_row_bands']) for r in rows)}))
