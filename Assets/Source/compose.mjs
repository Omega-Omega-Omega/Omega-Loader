// Omega Store and Omega Loader · vector Icon Composer documents
// The Omega LocSim 3.5.0 construction drawing sits under a newly bowed fold.
// Run on a Mac with Xcode and Node. No external packages are required.
import {execFileSync} from 'node:child_process'
import {fileURLToPath} from 'node:url'
const helper = fileURLToPath(new URL('Contours.swift',import.meta.url))
const contours = JSON.parse(execFileSync('xcrun',['swift',helper]))
import {mkdirSync, writeFileSync, existsSync} from 'node:fs'
import {join} from 'node:path'
const root = process.argv[2]
const padded = process.argv.includes('--bleed')
if (!root || ['OmegaStore','OmegaLoader'].some(n => existsSync(join(root, n+'.icon')))) {
  throw Error('Usage: node compose.mjs <new output directory> [--bleed]')
}
const color = hex => 'extended-srgb:' + hex.match(/../g).map(n => (parseInt(n,16)/255).toFixed(5)).join(',')+',1.00000'
const paint = c => Array.isArray(c) ? {'linear-gradient': c.map(color)} : {solid:color(c)}
const fills = (light, dark = light) => ({'fill-specializations': [{value:paint(light)}, {appearance:'dark',value:paint(dark)}]})
const path = d => '<path d="'+d+'" fill="white"/>'
const line = (d,w) => '<path d="'+d+'" stroke="white" stroke-width="'+w+'" stroke-linecap="round" stroke-linejoin="round" fill="none"/>'
function constructionCircle(r) {
  const arc = (radius,sweep) => {
    const a = 'A'+radius+' '+radius+' 0 1 '+sweep+' '
    return 'M'+(512-radius)+' 510'+a+(512+radius)+' 510'+a+(512-radius)+' 510Z'
  }
  return path(arc(r+1.75,1)+arc(r-1.75,0))
}
const seam = contours.seam
const mask = 'M0 0H848C802 233 679 471 501 576C369 656 201 684 0 700Z'
const rolled = 'C882 270 723 524 567 630C407 728 196 735 0 700Z'
const omega = contours.fill

// The crown and pinion use matching tangent-continuous tooth profiles.
// Starting at the apex of a tooth, curve inward to the root, then reflect.
function teeth(count, apex, root) {
  let d = 'M' + apex + ' 0'
  const pitch = Math.PI * 2 / count
  for (let i = 0; i < count; i++) {
    const p = (phase, t) => {
      const a = pitch * (i + phase)
      const r = apex + t * (root - apex)
      return [r * Math.cos(a), r * Math.sin(a)].map(f => f.toFixed(3)).join(' ')
    }
    d += 'C' + [p(.113,0), p(.194,.093), p(.21,.235)].join(' ')
       + 'L' + p(.26,.755)
       + 'C' + [p(.28,.92), p(.365,1), p(.50,1)].join(' ')
       + 'C' + [p(.635,1), p(.72,.92), p(.74,.755)].join(' ')
       + 'L' + p(.79,.235)
       + 'C' + [p(.806,.093), p(.887,0), p(1,0)].join(' ')
  }
  return d + 'Z'
}

function gear(outer) {
  // Three identical, radially repeated counters leave a single connected
  // silhouette for the glass effect, instead of seams where spokes meet.
  const arc = (r, end) => 'A'+r+' '+r+' 0 0 1 '+end
  const bore = r => 'M'+r+' 0'+arc(r, -r+' 0')+arc(r,r+' 0')+'Z'
  let wheel = outer ? teeth(36,330,282) + bore(26) : teeth(24,198,163) + bore(126)
  if (outer) {
    for (let n=0; n<3; n++) {
      const point = (x,y,i=n) => {
        const a = i * 2*Math.PI/3, c=Math.cos(a), s=Math.sin(a)
        return [(c*x-s*y).toFixed(3),(s*x+c*y).toFixed(3)].join(' ')
      }
      const x = Math.sqrt(208**2 - 61**2)
      wheel += 'M'+point(76,27)+'L'+point(x,27)
        + arc(34,point(x*242/208,61*242/208))
        + arc(242,point(x*242/208,-61*242/208,n+1))
        + arc(34,point(x,-27,n+1))+'L'+point(76,-27,n+1)
        + 'Q'+point(23.383,40.5)+' '+point(76,27)+'Z'
    }
  }
  return '<path transform="translate(512 512) scale(1.24)" fill-rule="evenodd" d="'+wheel+'" fill="white"/>'
}

for (const name of ['OmegaStore','OmegaLoader']) for (const folded of (padded ? [true] : [true,false])) {
 const store = name === 'OmegaStore'
 const dir = folded ? join(root,name+'.icon') : join(root,'Full Faces',name+'Face.icon')
 mkdirSync(join(dir,'Assets'),{recursive:true})
 const groups=[]
 let layers, clip
 function group(name,opacity,depth,masked=false,glass=false) {
   clip=masked && folded
   layers=[]
   groups.push({name,layers,shadow:{kind:'neutral',opacity},translucency:{enabled:depth>0,value:depth},refractivity:{enabled:glass,depth:0.12,strength:0.16}})
 }
 function layer(name,shape,light,dark=light,opacity=1,glass=true) {
   const file=name.replaceAll(' ','-')+'.svg'
   // Native exports always have an OS mask. The optional working documents
   // put the art inside a 128 pt gutter on a 1280 pt drawing surface, so
   // cropping only the gutter yields square, opaque in-app artwork.
   const surface = padded ? mask.replace('M0 0H848','M-128 -128H888L848 0').replace('0 700Z','0 700L-128 708Z') : mask
   if (clip) shape='<defs><clipPath id="peel">'+path(surface)+'</clipPath></defs><g clip-path="url(#peel)">'+shape+'</g>'
   if (padded) shape='<g transform="translate(102.4 102.4) scale(.8)">'+shape+'</g>'
   writeFileSync(join(dir,'Assets',file),'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'+shape+'</svg>\n')
   layers.push({name, 'image-name':file, ...fills(light,dark), opacity, glass})
 }
 if (folded) {
   group('Curled edge',0.94,0.02,false,true)
   layer('Peel lip',path(contours.fold),'ffffff','f0f5ff')
   layer('Fold reflection',path(seam+'C825 257 691 498 523 599C368 691 175 711 0 700Z'),['e1eaf6','ffffff'],['454f68','dde8fd'],0.84)
   layer('Rolled highlight',path('M0 700C163 711 377 719 533 610C707 500 837 252 848 0C846 255 714 514 543 620C387 727 170 720 0 700Z'),'ffffff','dce6ff',0.36)
   layer('Peel underside',path(seam+rolled),['7995bd','edf8ff'],['282e3d','a2b6d2'])

 }

 // The entire artwork stays centered at (512,512). Only the peel masks it.
 if (store) {
   const enamel = ['f5fcff','d2f1ff'], electric = ['4deaff','147eff']
   group('Glass drafting tools',.69,.08,true,true)
   layer('Diagonal up',line('M254 787L572 237',90),enamel,electric,.85)
   layer('Diagonal down',line('M452 237L770 787',90),enamel,electric,.86)
   layer('Crosspiece',line('M195 635H829',90),enamel,electric,.85)
   group('Store sheet',.12,.015,true)
   layer('Azure',path('M-128 -128H1152V1152H-128Z'),['00bcff','0055ee'],['192735','061017'])
 } else {
   group('Silver movement',.78,.045,true,true)
   layer('Drive wheel',gear(true),['fcfcfe','e5e5eb'],['ecf1f6','b6c3ce'],.92)
   layer('Pinion',gear(false),['e5e6ed','b5bac6'],['8b98a5','6c7888'],.67)
   group('Settings sheet',.12,.015,true)
   layer('Graphite',path('M-128 -128H1152V1152H-128Z'),['b2b3b9','74747e'],['34373f','141720'])
 }

 if (folded) {
   group('Omega engineering drawing',0,0)
   layer('Omega outline',path(contours.omega),'ffffff')
   layer('Omega frost',path(omega),'a8e3ff','a8e3ff',0.42,false)
   const guide=(name,shape,alpha)=>layer(name,shape,'dcf6ff','dcf6ff',alpha,false)
   for(const r of [226,356])guide('Construction circle '+r,constructionCircle(r),0.55)
   guide('Ascending diagonal',line('M0 1024L1024 0',3),0.36)
   guide('Descending diagonal',line('M0 0L1024 1024',3),0.36)
   for(let n=128;n<1024;n+=128){
     guide('Grid horizontal '+n,line('M0 '+n+'H1024',n===512?4:3),0.53)
     guide('Grid vertical '+n,line('M'+n+' 0V1024',n===512?4:3),0.53)
   }
 }
 const doc = {...fills(['0097ff','0046cc']),groups,
   'supported-platforms': {squares: store ? ['iOS'] : 'shared'}}
 writeFileSync(join(dir,'icon.json'),JSON.stringify(doc,null,2)+'\n')
}
