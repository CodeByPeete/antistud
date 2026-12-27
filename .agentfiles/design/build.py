import json,pathlib,re,sys
d=pathlib.Path(__file__).parent;r=lambda f:(d/f).read_text()
LD="0 Black #1B2A34, 1 Blue #1E5AA8, 2 Green #00852B, 3 Dark_Turquoise #069D9F, 4 Red #B40000, 10 Bright_Green #58AB41, 14 Yellow #FAC80A, 15 White #F4F4F4, 19 Tan #D7BA8C, 25 Orange #D67923, 26 Magenta #901F76, 27 Lime #A5CA18, 28 Dark_Tan #897D62, 29 Bright_Pink #FF9ECD, 30 Medium_Lavender #A06EB9, 31 Lavender #CDA4DE, 70 Reddish_Brown #5F3109, 71 Light_Bluish_Grey #969696, 72 Dark_Bluish_Grey #646464, 78 Light_Nougat #FFC995, 84 Medium_Nougat #AA7D55, 191 Bright_Light_Orange #FCAC00, 272 Dark_Blue #19325A, 288 Dark_Green #00451A, 320 Dark_Red #720012, 321 Dark_Azure #469BC3, 322 Medium_Azure #68C3E2, 330 Olive_Green #77774E, 353 Coral #FF6D77, 378 Sand_Green #708E7C, 379 Sand_Blue #70819A, 484 Dark_Orange #91501C, 36 Trans_Red #C91A09, 46 Trans_Yellow #F5CD2F, 47 Trans_Clear #FCFCFC, 334 Chrome_Gold #DFC176, 297 Pearl_Gold #AA7F2E"
ld={x.split()[0]:x.split()[1:] for x in LD.split(', ')}
fix=lambda s:re.sub(r'(\.\d)00\b',r'\1',s)
js='const PART=%s,LD=%s;\n'%(json.dumps(r('part.txt')),json.dumps(ld))+r('geo.js')+r('gl.js')+r('icons.js')+r('app.js')
demo=sys.argv[2] if len(sys.argv)>2 else ''
out='<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Part editor</title><style>'+r('style.css')+(':root{color-scheme:%s}'%(sys.argv[3] if len(sys.argv)>3 else 'light dark'))+'</style><body>'+r('body.html')+'<script>'+(('function demo(){%s}\n'%demo) if demo else '')+fix(js)+'</script></body></html>'
open(sys.argv[1],'w').write(out);print(len(out))
