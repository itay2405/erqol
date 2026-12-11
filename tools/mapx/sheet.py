import sys
from tiles import *
from archive import bxf4
from PIL import ImageDraw
m,l,x,y=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4])
bhd=open('mt.bhd','rb').read(); bdt=open('mt.bdt','rb').read()
vs=[]
for n,d in bxf4(bhd,bdt):
    p=n.split('\\')[-1].split('.')[0].split('_')
    if (p[2],p[3],int(p[4]),int(p[5]))==(m,l,x,y): vs.append((p[6],d))
cols=min(8,len(vs)); rows=(len(vs)+cols-1)//cols
sheet=Image.new('RGB',(cols*160,rows*160))
for i,(mm,d) in enumerate(vs):
    im=image(d).convert('RGB').resize((155,155)); ImageDraw.Draw(im).text((4,4),mm,fill=(255,255,0))
    sheet.paste(im,((i%cols)*160,(i//cols)*160))
sheet.save('var.jpg')
