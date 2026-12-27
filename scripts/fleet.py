"""Bake Switchback's small sign and window atlas. Run with Pillow and PyObjC on macOS."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import math
import io
import AppKit as kit

sheet = Image.new("RGBA", (1024, 1024), "#fafafa")
d = ImageDraw.Draw(sheet)
ink, gold, chalk, jade, red = "#132339","#ffbf30","#fffade","#006148","#b42722"
def cell(i, color):
    global x,y
    x, y = i%4*256, i//4*64
    d.rectangle((x,y,x+255,y+63), color)
def rect(a,b,c,e,color):
    d.rectangle((x+a,y+b,x+c,y+e), color)
def write(label, color, width=224, height=39, face="DIN Condensed Bold", center=128, mid=32):
    size=64
    while True:
        f=ImageFont.truetype("/System/Library/Fonts/Supplemental/"+face+".ttf",size)
        a,b,c,e=f.getbbox(label)
        if c-a<width and e-b<height: break
        size-=1
    d.text((x+center-(a+c)/2,y+mid-(b+e)/2), label,font=f,fill=color)
for i in range(32):
    cell(i, chalk if i<16 else gold)
    d.rounded_rectangle((x+4,y+4,x+251,y+59),5,outline=ink,width=3)
    rect(7,7,28,56,"#264980")
    write("IND",chalk,19,10,center=18,mid=42)
    d.ellipse((x+12,y+13,x+23,y+24),fill=chalk)
    place=["HP 34","HP 58","HP 01","HP 66","HP 33","HP 42","HP 03","HP 02","DL 3C","PB 10","CH 01","HR 26","DL 8C","PB 65","CH 04","HR 51"][i%16]
    write(f"{place} {chr(65+i*7%23)} {1000+(4179*i+2713)%9000}",ink,208,40,center=139)
for i,(s,bg,fg) in enumerate([
    ("HIMACHAL   LOCAL",ink,gold),("HIMACHAL",jade,chalk),("MOUNTAIN  EXPRESS",jade,chalk),
    ("HILL  TAXI",gold,ink),("TOURIST",ink,gold),("ALL  INDIA  PERMIT",red,chalk),
    ("HORN",red,gold),("PLEASE",red,gold),("USE DIPPER AT NIGHT",ink,chalk),("GOODS    CARRIER",ink,gold),
    ("BLOW",jade,chalk),("HIMALAYAN",ink,chalk),("STOP",red,chalk),("KEEP  DISTANCE",gold,red),
    ("4 × 4",ink,chalk),("HILL  SERVICE",jade,chalk)
]):
    cell(32+i,bg)
    rect(3,3,252,5,fg);rect(3,58,252,60,fg)
    write(s,fg,233,40,"Arial Narrow Bold")
# Use the native text shaper for conjuncts and pre-base vowel marks.
def board(tile, text, bg, ink):
    cell(tile,bg)
    label = kit.NSString.stringWithString_(text)
    props = {kit.NSFontAttributeName:kit.NSFont.fontWithName_size_("KohinoorDevanagari-Semibold",100),
             kit.NSForegroundColorAttributeName:kit.NSColor.whiteColor()}
    plate = kit.NSImage.alloc().initWithSize_((1200,200))
    plate.lockFocus()
    label.drawAtPoint_withAttributes_((2,2),props)
    plate.unlockFocus()
    bitmap=kit.NSBitmapImageRep.imageRepWithData_(plate.TIFFRepresentation())
    data=bitmap.representationUsingType_properties_(kit.NSBitmapImageFileTypePNG,{})
    mask=Image.open(io.BytesIO(bytes(data))).getchannel("A")
    mask=mask.crop(mask.getbbox())
    mask.thumbnail((225,41),Image.Resampling.LANCZOS)
    a,b=x+128-mask.width//2,y+32-mask.height//2
    sheet.paste(ink,(a,b,a+mask.width,b+mask.height),mask)
    rect(3,3,252,5,ink)
    rect(3,58,252,60,ink)
board(36,"हिमाचल परिवहन",jade,chalk)
board(42,"जय भोलेनाथ",red,gold)
board(43,"पहाड़ी एक्सप्रेस",ink,gold)
for i in range(48,52):
    cell(i,[ink,red,jade,"#1d5491"][i%4])
    for j in range(0,256,32):
        d.polygon([(x+j,y+32),(x+j+16,y+6),(x+j+32,y+32),(x+j+16,y+58)],fill=gold)
        d.polygon([(x+j+6,y+32),(x+j+16,y+14),(x+j+26,y+32),(x+j+16,y+50)],fill=red if i%2==0 else jade)
        d.ellipse((x+j+12,y+27,x+j+20,y+37),fill=chalk)
    for t in [3,59]:rect(0,t,255,t+2,chalk)
for i in range(52,56):
    cell(i,["#0b615d",ink,"#ae3024","#e28428"][i-52])
    for s in [-1,1]:
        for j in range(3):
            d.line([(x+128+s*(44+j*30),y+51),(x+128+s*(64+j*30),y+15)],fill=gold,width=9)
    for k in range(12):
        a=k*math.pi/6
        u,v=x+128+math.cos(a)*24,y+32+math.sin(a)*18
        d.ellipse((u-8,v-7,u+8,v+7),fill=chalk if k%2 else gold)
    d.ellipse((x+113,y+19,x+143,y+45),fill=red)
    d.ellipse((x+120,y+25,x+136,y+39),fill=gold)
# Window cards. Occupants in silhouette behind reflected sky.
for i in range(56,64):
    cell(i,ink)
    for j in range(64):
        rect(0,j,255,j,(32+j//2,45+j//2,53+j//2))
    rect(0,52,255,63,"#111820")
    if i==56:continue
    if i==60:
        cell(i, "#101a21")
        write("V O L V O","#edf2ef",235,39,"Arial Bold")
        continue
    for j,u in enumerate({57:[62],58:[61,190],59:[124],60:[75,190],61:[180],62:[70,171],63:[119]}[i]):
        w = 17 if i in [57,58] else 25
        h = 17+(i*3+j*7)%9
        d.rounded_rectangle((x+u-w-13,y+h+7,x+u+w+13,y+56),10,fill="#182029")
        d.ellipse((x+u-w,y+h,x+u+w,y+h+21),fill="#211c1c")
        d.ellipse((x+u-w,y+h-3,x+u+w,y+h+12),fill="#11171c")
        d.ellipse((x+u-2*w,y+h+17,x+u+2*w,y+63),fill="#15212b")
    rect(1,1,254,4,ink)
sheet.save(Path(__file__).resolve().parents[1]/"crates/render/src/traffic/fleet/paint.png", optimize=True)
