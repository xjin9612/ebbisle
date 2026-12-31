// 內建寵物「船長阿浮」的畫法。用 index.html 預覽並輸出 spritesheet。
const {sin,cos,abs,max,min,PI}=Math,TAU=PI*2,f=n=>+n.toFixed(2);
const el=(x,y,a,b,c,r=0)=>`<ellipse cx="${f(x)}" cy="${f(y)}" rx="${f(max(0,a))}" ry="${f(max(0,b))}" fill="${c}" transform="rotate(${f(r)} ${f(x)} ${f(y)})"/>`;
const pa=(d,c,w=0,s='none')=>`<path d="${d}" fill="${c}" stroke="${s}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
let uid=0;

const CELL={w:192,h:208,columns:8};
// 狀態、剩餘額度在這個百分比以下才用、影格數、每格毫秒、畫的時候用的剩餘額度、只給哪種語言用
const CLIPS=[
  ['idle',null,16,200,1],['idle',60,16,200,.5],['idle',30,16,200,.2],
  ['running',null,8,90,1],['running',60,8,90,.5],['running',30,8,90,.2],
  ['busy',null,8,110,.8],['waiting',null,8,110,.8],['swamped',null,8,110,.8],['stuck',null,8,300,.8],['sleep',null,8,300,.8],
  ['low',null,8,120,.1],['empty',null,8,220,0],['offline',null,8,200,.8],
  ['done',null,8,90,.8],['reset',null,16,110,1],['hurry',null,8,90,.8],['poke',null,8,120,.8],
  ['waiting',null,8,110,.8,'en'],['reset',null,16,110,1,'en'],['hurry',null,8,90,.8,'en'],
];
// 牌子上的字和字級
const SAYS={waiting:{zh:['欸！',20],en:['Hey!',18]},hurry:{zh:['快用！',16],en:['Use it!',12.5]},reset:{zh:['滿了！',16],en:['Full!',17]}};

const f3=n=>+n.toFixed(4);
/** 畫一格。u 是這個動作播到哪（0 到 1，頭尾相接），level 是剩餘額度（0 到 1），lang 是牌子上的字用哪種語言。 */
function draw(suit, st, u, level, lang='zh') {
  const K='#1a2042',N='#323c66',ND='#222a4e',NL='#6c7bb3',C='#fffaf4',CD='#dbe0f1',BL='#2f62d6',BD='#1f429c',BH='#7fa8f7',G='#f6c550',GD='#cf8f22',O='#ffa23a',low=st==='low',dead=st==='empty',id='c'+uid++;
  // n 必須是整數，動作才會頭尾相接
  const w=(n=1,p=0)=>sin(TAU*(n*u+p)),b=abs(w());
  let rot=0,sx=1+w()*.01,sy=1-w()*.016,dy=0,look=0,eye=1,beak=0,fl=[32,32],feet=[w()*7,w()*7],brow=0,tilt=0,over='',front='',hat=0;
  if(st==='idle'){look=u>.3&&u<.5?2.2:u>.55&&u<.75?-2.2:0;eye=u>.8&&u<.86?.1:1}
  if(suit==='sage')fl[0]=58+w()*13;
  if(st==='running'){fl=[18+w(2)*9,18-w(2)*9];look=w()*1.4;brow=1;feet=[w()*12,-w()*12]}
  if(st==='busy'){rot=w()*1.2;fl=[24+w(2)*17,24-w(2)*17];eye=-4;beak=.5+w(2)*.15;feet=[w(2)*20,-w(2)*20];tilt=w()*3;hat=-b*3}
  if(st==='waiting'){sy=1+b*.04;sx=1-b*.025;beak=.45+b*.55;fl=[30,128+w(2)*18];eye=1.08;tilt=-4;hat=-b*3}
  if(st==='swamped'){rot=w(2)*.7;fl=[148+w(2)*5,148-w(2)*5];brow=-1;beak=.7+w(2,.1)*.12;look=w()*3;eye=1.1;sy=.98}
  if(st==='stuck'){eye=-6;fl=[14,120+w()*3];tilt=6;feet=[w()*7,0]}
  if(st==='sleep'){eye=-3;sy=.965-w()*.022;sx=1.025+w()*.016;fl=[12,12];tilt=8;feet=[0,0]}
  if(low){rot=w(2)*.5;dy=6;sx=1.04;sy=.95;eye=-2;beak=.3+w(2)*.08;fl=[18,18];feet=[4,-4];tilt=5}
  if(dead){dy=9;sx=1.05;sy=.93;eye=-5;beak=.25;fl=[8,8];feet=[3,-3];tilt=9}
  if(st==='offline'){brow=-1;tilt=7*w();fl=[46,46];look=w()*2.5}
  if(st==='done'){dy=3;sy=1+b*.04;sx=1-b*.025;eye=-1;beak=.85;fl=[128+w(2)*9,128-w(2)*9];feet=[26+w()*10,-26-w()*10];hat=-b*7}
  const PUMP=.44,pump=st==='reset'&&u<PUMP;
  if(st==='reset'){const p=abs(sin(PI*8*u));if(pump){eye=1.12;beak=.35;fl=[70+p*24,70+p*24];sy=1-p*.05;sx=1+p*.03}else{eye=-1;beak=.9;dy=5;hat=-p*4;fl=[130,130];feet=[24,-24];sy=1+p*.04}}
  if(st==='hurry'){rot=w(2)*1;eye=1.14;beak=.6+b*.3;fl=[30,120+w(2)*14];brow=-1;feet=[w(2)*16,-w(2)*16]}
  if(st==='poke'){eye=-1;beak=.4;tilt=w()*7;fl=[60+w(2)*12,60-w(2)*12];hat=-2}
  const lv=st==='reset'?(pump?.05+u/PUMP*.95:1.08+sin((u-PUMP)*42)*.12*Math.exp(-(u-PUMP)*8)):level;
  const RB=dead?'#8d95b3':low||lv<.25?'#ef7d3a':BL,air=dead?0:low?min(lv,.2):lv,T=(dead?4.5:6.5)+12.5*air;
  const RY=107+dy*.6,sag=low||dead?9:0;
  const lg=(n,a,b,v=1)=>`<linearGradient id="${id}${n}" x1="0" y1="0" x2="${v?.35:1}" y2="${v}"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`,gr=n=>`url(#${id}${n})`;
  const defs=lg('n','#4b588d',ND)+lg('b','#4a80ee',BD)+lg('g','#ffe08a',GD)+lg('i','#141a38','#4d86ee',1);
  const rope=k=>['7 '+K,'3.4 '+G].map(v=>{const [w,c]=v.split(' ');return pa(`M${f(k*37)} -20L${k*51} ${f(RY-3)}`,'none',w,c)}).join('')+`<path d="M${f(k*37)} -20L${k*51} ${f(RY-3)}" stroke="${GD}" stroke-width="3.4" stroke-dasharray="1.6 4.400"/>`;
  const arc=v=>`M-50 ${f(RY)}C-50 ${f(RY+v)} 50 ${f(RY+v)} 50 ${f(RY)}`;
  const tube=(v,base)=>pa(arc(v),'none',T+5.4,K)+pa(arc(v),'none',T,RB)+`<path d="${arc(v)}" fill="none" stroke="${G}" stroke-width="${f(T)}" pathLength="100" stroke-dasharray="11.6 11.4" stroke-dashoffset="-9.7"/><path d="${arc(v)}" fill="none" stroke="${base}" stroke-width="${f(T)}" pathLength="100" stroke-dasharray="8.6 14.4" stroke-dashoffset="-11.2"/>`;
  const foot=(k,a)=>`<g transform="translate(${k*15} 131) rotate(${f(a)})"><path d="M-6 -4C-11 3 -11 9 -7 10C-4 10.500 -4 9 -3 9C-2 11 2 11 3 9C4 9 4 10.500 7 10C11 9 11 3 6 -4Z" fill="${O}" stroke="${K}" stroke-width="2.600" stroke-linejoin="round"/></g>`;
  // 翅膀加寬袖，金邊白裡
  const flip=(k,a,held='')=>`<g transform="translate(${k*36} 90) rotate(${f(-k*a)}) scale(${k} 1)">${held}<path d="M-6 6C-7 16 -4 25 3 28C9 25 9 14 6 6Z" fill="${N}" stroke="${K}" stroke-width="2.600" stroke-linejoin="round"/><path d="M-7 -5C-9 4 -12 12 -12.500 17Q-1 22 11 16C10 8 9 0 6 -6Z" fill="${gr('b')}" stroke="${K}" stroke-width="2.600" stroke-linejoin="round"/><path d="M-11 13.500Q-1 18 10 12.500" fill="none" stroke="${G}" stroke-width="2.800"/></g>`;
  const body='M0 34C25 34 42 48 42 68C42 77 39.500 82 39 86C45 92 48 100 48 108C48 127 27 135 0 135C-27 135 -48 127 -48 108C-48 100 -45 92 -39 86C-39.500 82 -42 77 -42 68C-42 48 -25 34 0 34Z';
  const patch='M0 57C6 45 35 46 35 69C35 78 30 83 27 86C35 92 39 101 39 111C39 128 19 134 0 134C-19 134 -39 128 -39 111C-39 101 -35 92 -27 86C-30 83 -35 78 -35 69C-35 46 -6 45 0 57Z';
  let g=pa(body,gr('n'))+`<clipPath id="${id}"><path d="${body}"/></clipPath><clipPath id="${id}p"><path d="${patch}"/></clipPath><g clip-path="url(#${id})">`
    +pa(patch,C)+`<g clip-path="url(#${id}p)">`+pa('M30 82C42 100 36 124 6 135L50 135V90Z',CD)+el(0,90,36,7,CD)+'</g>'+el(-29,53,2.6,6.5,NL,38)+'</g>'+pa(body,'none',2.8,K);
  // 披肩：左右兩片，中間露出白肚子
  const cape='M-39 84Q0 97 39 84C46 92 50 101 50 110L28 114C24 104 14 98 0 97C-14 98 -24 104 -28 114L-50 110C-50 101 -46 92 -39 84Z';
  g+=pa(cape,gr('b'),2.8,K)+pa('M-28.500 110C-24 101 -13 95.500 0 95C13 95.500 24 101 28.500 110','none',2.6,G)+pa('M-37 87Q0 100 37 87','none',5.5,K)+pa('M-37 87Q0 100 37 87','none',3,C);
  g+=el(0,95.5,6.4,6.4,K)+el(0,95.5,4.9,4.9,gr('g'))+(suit==='captain'?pa('M0 92.200V98.500M-2.800 96Q0 100 2.800 96M-1.700 93.800H1.700','none',1.3,BD):el(0,95.5,2.8,2.8,BL)+el(-.9,94.500,.9,.9,'#fff'));
  // 臉
  const ex=17.5,ey=69;let face='';
  for(const k of[-1,1]){const x=k*ex+look;face+=el(k*27+look*.6,ey+10,5.2,3.2,'#ffb1b6');
    if(eye===-1)face+=pa(`M${f(x-5.5)} ${ey+2.5}Q${f(x)} ${ey-7} ${f(x+5.5)} ${ey+2.5}`,'none',3.2,K);
    else if(eye===-2)face+=pa(k<0?`M${f(x-5)} ${ey-5}L${f(x+4)} ${ey}L${f(x-5)} ${ey+5}`:`M${f(x+5)} ${ey-5}L${f(x-4)} ${ey}L${f(x+5)} ${ey+5}`,'none',3,K);
    else if(eye===-3)face+=pa(`M${f(x-5.5)} ${ey}Q${f(x)} ${ey+5.5} ${f(x+5.5)} ${ey}`,'none',3,K);
    else if(eye===-4){let d='';for(let i=0;i<=26;i++){const a=i*.55+TAU*u*k,q=i*.26;d+=`${i?'L':'M'}${f(x+cos(a)*q)} ${f(ey+sin(a)*q)}`}face+=pa(d,'none',2,K)}
    else if(eye===-5)face+=pa(`M${f(x-4.5)} ${ey-4.5}L${f(x+4.5)} ${ey+4.5}M${f(x+4.5)} ${ey-4.5}L${f(x-4.5)} ${ey+4.5}`,'none',3,K);
    else if(eye===-6)face+=el(x,ey+2,6.2,5.6,K)+el(x,ey+3,4.6,4,gr('i'))+el(x-1.8,ey+2,1.5,1.5,'#fff')+pa(`M${f(x-8)} ${ey-7}H${f(x+8)}V${ey-.5}H${f(x-8)}Z`,C)+pa(`M${f(x-7)} ${ey-.5}H${f(x+7)}`,'none',2.8,K);
    else if(eye<.5)face+=pa(`M${f(x-5.5)} ${ey+1}H${f(x+5.5)}`,'none',3,K);
    else face+=el(x,ey,6.6,7.9*eye,K)+el(x,ey+1,5,6.2*eye,gr('i'))+el(x-1.9,ey-3,2.4,2.7,'#fff')+el(x+2.2,ey+3,1.2,1.3,'#fff');
    if(brow)face+=pa(brow>0?`M${f(x-k*6)} ${ey-8.5}L${f(x+k*5)} ${ey-11}`:`M${f(x-k*4)} ${ey-12.5}L${f(x+k*6)} ${ey-9}`,'none',2.8,K)}
  const bx=look*1.2,by=77,o=beak*12;
  if(beak>.05)face+=pa(`M${f(bx-6)} ${by}C${f(bx-6)} ${f(by+o*1.25)} ${f(bx+6)} ${f(by+o*1.25)} ${f(bx+6)} ${by}Z`,'#8c2f3b',2.4,K)+(beak>.4?el(bx,by+o*.66,2.9,o*.18,'#ff8f8f'):'');
  face+=pa(`M${f(bx-7.5)} ${by}C${f(bx-5)} ${by-6} ${f(bx+5)} ${by-6} ${f(bx+7.5)} ${by}C${f(bx+4)} ${by+3.2} ${f(bx-4)} ${by+3.2} ${f(bx-7.5)} ${by}Z`,O,2.4,K)+pa(`M${f(bx-3)} ${by-2.4}Q${f(bx-1)} ${by-3.4} ${f(bx+1.500)} ${by-3.1}`,'none',1.4,'#ffdfa8');
  if(st==='sleep'){const r=4+(1-cos(TAU*u))*2.6;face+=`<circle cx="${f(bx+8+r*.7)}" cy="${f(by+2+r*.3)}" r="${f(r)}" fill="#dcecff" fill-opacity=".88" stroke="${K}" stroke-width="1.8"/>`+el(bx+6+r*.7,by,1.3,2,'#fff',30)}
  if(low)for(const k of[-1,1]){const v=(u+(k>0?.5:0))%1;face+=el(k*24,ey+7+v*13,2.5*(1-v*.4),3.6*(1-v*.4),'#6fb7f2')}
  // 帽子
  const swing=w(1,.15)*6;
  const hats={
    captain:pa('M-25 41C-41 27 -27 13 0 13C27 13 41 27 25 41Z',C,2.8,K)+pa('M14 15.500C31 19 34 30 23 39L8 40C18 34 20 24 14 15.500Z',CD)+pa('M-26 37Q0 45 26 37L27 46Q0 55 -27 46Z',gr('b'),2.8,K)+pa('M-25.500 40.200Q0 48 25.500 40.200','none',1.8,G)
      +pa('M-25 47Q0 56 25 47Q18 60 0 60Q-18 60 -25 47Z',K,2,K)+pa('M-15 53.500Q0 58 13 54','none',1.8,NL)+el(0,36,8.6,8.6,K)+el(0,36,7,7,gr('g'))+pa('M0 31.500V40.500M-4 37Q0 42.500 4 37M-2.400 33.800H2.400','none',1.8,BD),
    sage:[-1,1].map(k=>`<g transform="translate(${k*27} 42) rotate(${f(-k*34+swing*.7)})">`+pa('M-3 0L-5 27L0 24L5 27L3 0Z',gr('b'),2.4,K)+pa('M-4 20L0 17.500L4 20','none',1.8,G)+'</g>').join('')
      +pa('M-22 43L-19 20Q0 13 19 20L22 43Q0 51 -22 43Z',gr('b'),2.8,K)+[-10,0,10].map(x=>pa(`M${x*.9} ${19-abs(x)*-.05}L${x} 44`,'none',1.7,G)).join('')
      +pa('M-29 19Q0 6 29 19L27 25.500Q0 14 -27 25.500Z',gr('g'),2.6,K)+pa('M-25 38Q0 47 25 38L26 47Q0 56 -26 47Z',gr('g'),2.6,K)+el(0,46,5.6,5.6,K)+el(0,46,4,4,BL)+el(-1.3,44.700,1.2,1.2,'#fff'),
  }
  g+=`<g transform="rotate(${tilt} 0 80)">${face}<g transform="translate(0 ${f(hat-(suit==='captain'?4:0))}) rotate(${suit==='captain'?-6:0} 0 40)">${hats[suit]}</g></g>`;
  // 道具
  const star=(x,y,q,c=G)=>pa(`M${f(x)} ${f(y-q)}Q${f(x+q*.18)} ${f(y-q*.18)} ${f(x+q)} ${f(y)}Q${f(x+q*.18)} ${f(y+q*.18)} ${f(x)} ${f(y+q)}Q${f(x-q*.18)} ${f(y+q*.18)} ${f(x-q)} ${f(y)}Q${f(x-q*.18)} ${f(y-q*.18)} ${f(x)} ${f(y-q)}Z`,c,1.8,K);
  if(st==='running'||st==='busy')front=pa('M-20 90H20L23 109H-23Z','#eef1fb',2.8,K)+pa('M-23 109H23V112.500H-23Z','#b9c2de',2.6,K)+pa('M-7 99.500C-3 95 3 95 6 99.500L10 96V103L6 99.500C3 104 -3 104 -7 99.500Z',BL);
  if(st==='done')for(let i=0;i<10;i++){const v=(u+i/10)%1,k=i%2?1:-1,x=k*(42+v*22+i*1.2),y=40+v*66-sin(v*PI)*26;over+=`<rect x="${f(x)}" y="${f(y)}" width="5" height="6.500" rx="1" fill="${[G,BH,'#ff8f9a','#fff'][i%4]}" stroke="${K}" stroke-width=".8" opacity="${f(min(1,v*8)*(1-v*v))}" transform="rotate(${f(360*u+i*50)} ${f(x+2)} ${f(y+3)})"/>`}
  if(low)for(let i=0;i<3;i++){const v=(u+i/3)%1;over+=`<circle cx="${f(55+v*18)}" cy="${f(RY+4-v*9)}" r="${f(2+v*4)}" fill="#fff" stroke="${K}" stroke-width="1.6" opacity="${f(1-v)}"/>`}
  if(st==='busy'){for(let i=0;i<4;i++){const a=PI*(u+i/2),x=cos(a)*64,y=66+sin(a)*24;over+=`<g transform="translate(${f(x)} ${f(y)}) rotate(${f(sin(a*2)*18)})">`+pa('M-9 -11H5L9 -7V11H-9Z','#fff',2.4,K)+pa('M-5 -4H4M-5 1H5M-5 6H2','none',1.8,i%2?BL:'#ff8f9a')+'</g>'}
    for(let i=0;i<4;i++){const v=(u+i/4)%1,k=i%2?1:-1;over+=el(k*(40+v*20),50-v*12+v*v*22,2.4*(1-v*.4),3.6*(1-v*.4),'#6fb7f2',-k*40)}}
  if(st==='swamped')[[-66,38,0],[66,34,.35],[-70,72,.6],[70,68,.15],[-60,104,.8],[62,102,.5]].forEach(([x,y,p],i)=>{const v=(u+p)%1,q=min(1,v*7)*(1+.18*max(0,1-v*5))*min(1,(1-v)*9);over+=`<g transform="translate(${x} ${f(y+w(2,i/6)*1.5)}) scale(${f3(q)})">`+pa(x<0?'M-14 -11H12Q16 -11 16 -7V6Q16 10 12 10H11L17 17L3 10H-14Q-18 10 -18 6V-7Q-18 -11 -14 -11Z':'M14 -11H-12Q-16 -11 -16 -7V6Q-16 10 -12 10H-11L-17 17L-3 10H14Q18 10 18 6V-7Q18 -11 14 -11Z',['#fff','#ffe3e5','#e3ecff'][i%3],2.6,K)+(i%2?el(-6,0,2,2,K)+el(0,0,2,2,K)+el(6,0,2,2,K):pa('M0 -6V1.500','none',3.4,'#e5484d')+el(0,6,1.9,1.9,'#e5484d'))+'</g>'});
  if(dead){over+=`<g transform="translate(${f(38+w()*4)} ${f(44-u*30)})" opacity="${f(min(1,u*5)*(1-u*u))}">`+pa('M-10 12C-14 -2 -9 -13 0 -13C9 -13 13 -3 10 9C14 15 17 17 21 16C15 23 3 22 0 16C-3 20 -8 18 -10 12Z','#fff',2.4,K)+el(-3.500,-3,1.7,2.3,K)+el(3.500,-3,1.7,2.3,K)+el(0,3,1.8,2.2,K)+'</g>'}
  if(st==='reset'){if(pump)for(let i=0;i<3;i++){const v=(u*9+i/3)%1;over+=pa(`M${f(74-v*18)} ${f(RY-5+i*5)}h9`,'none',3,BH)}
    else [[-62,60],[62,52],[-54,28],[56,88],[-68,92]].forEach(([x,y],i)=>over+=star(x,y,6+abs(w(2,i/7))*6,i%2?'#fff':G))}
  if(st==='stuck')over+=pa('M-37 14L-16 30M-39 30L-14 26M-26 8L-22 34M-35 22Q-30 20 -29 12M-38 34Q-25 30 -20 14','none',1.5,'#c9d0e6')+[0,1,2].map(i=>el(52+i*9,40,2.900,2.900,u*4>i+.9?'#fff':'#8d95b3')).join('');
  if(st==='offline'){const j=2+b*4,wire=k=>`M${k*52} 122C${k*46} 134 ${k*30} 124 ${f(k*(18+j))} 111`;
    front=[-1,1].map(k=>pa(wire(k),'none',6.4,K)+pa(wire(k),'none',3,'#ff8f9a')).join('')
      +pa(`M${f(-7-j)} 106H${f(1-j)}M${f(-7-j)} 116H${f(1-j)}`,'none',3.4,K)+pa(`M${f(-22-j)} 104Q${f(-22-j)} 101 ${f(-19-j)} 101H${f(-7-j)}V121H${f(-19-j)}Q${f(-22-j)} 121 ${f(-22-j)} 118Z`,'#fff',2.8,K)
      +pa(`M${f(7+j)} 101H${f(19+j)}Q${f(22+j)} 101 ${f(22+j)} 104V118Q${f(22+j)} 121 ${f(19+j)} 121H${f(7+j)}Z`,'#fff',2.8,K)+pa(`M${f(9.500+j)} 106h4M${f(9.500+j)} 116h4`,'none',2.6,K);
    over+=`<text x="56" y="${f(48+w()*2)}" font-size="30" font-weight="900" text-anchor="middle" fill="#fff" stroke="${K}" stroke-width="5" paint-order="stroke">?</text>`}
  if(st==='hurry')front=`<g transform="translate(0 102) rotate(${f(w(2,.1)*7)})">`+el(-9,-13,5.5,4,G,-32)+el(9,-13,5.5,4,G,32)+pa('M-14 -13A6 5 0 0 1 -4 -17M14 -13A6 5 0 0 0 4 -17M-8 12L-11 17M8 12L11 17','none',2.8,K)+el(0,0,14.800,14.800,K)+el(0,0,12.400,12.400,gr('g'))+el(0,0,9.400,9.400,'#fff')+pa(`M0 0L${f(w()*7)} ${f(-cos(TAU*u)*7)}M0 0L3.500 2.500`,'none',2.2,K)+'</g>';
  if(st==='poke')for(let i=0;i<4;i++){const v=(u+i/4)%1,k=i%2?1:-1;over+=`<g transform="translate(${f(k*(44+sin(v*7)*5+i*3))} ${f(84-v*62)}) scale(${f3(.6+v*.6)})" opacity="${f(min(1,v*8)*(1-v*v*v))}">`+pa('M0 8C-16 -3 -8 -13 0 -5C8 -13 16 -3 0 8Z','#ff7f92',2.4,K)+'</g>'}
  // 羽扇：柄在翅膀末端
  const fan=suit==='sage'&&!['running','busy','offline','hurry'].includes(st)?`<g transform="translate(3 24) rotate(${f(st==='idle'?-28:-12)})">`+[-52,-31,-10.500,10.500,31,52].map(a=>`<path transform="rotate(${a})" d="M-3 3C-8.500 14 -7 26 0 31C7 26 8.500 14 3 3Z" fill="${C}" stroke="${K}" stroke-width="2.200"/><path transform="rotate(${a})" d="M0 8V24" stroke="${CD}" stroke-width="1.800"/>`).join('')+el(0,4,6.4,6.4,K)+el(0,4,4.8,4.8,gr('g'))+el(0,4,2,2,BL)+'</g>':'';
  const sq=`translate(0 ${f(dy)}) translate(0 112) scale(${f3(sx)} ${f3(sy)}) translate(0 -112)`;
  const [say,size]=st==='reset'&&pump?[]:SAYS[st]?.[lang]??[];
  const bubble=say?`<g transform="translate(-68 ${f(40+w()*2)}) rotate(-7)">`+pa('M-20 -15H16Q22 -15 22 -9V8Q22 14 16 14H12L21 24L2 14H-20Q-26 14 -26 8V-9Q-26 -15 -20 -15Z','#fff',2.8,K)+`<text x="-2" y="${f(size*.35)}" text-anchor="middle" font-size="${size}" font-weight="800" fill="${K}">${say}</text></g>`:'';
  const Z=1;
  return `<defs>${defs}<clipPath id="${id}e"><rect x="-130" y="0" width="260" height="220"/></clipPath></defs><g clip-path="url(#${id}e)"><g transform="scale(${Z}) rotate(${f(rot)})">${tube(-16,CD)}${rope(-1)}${rope(1)}<g transform="${sq}">${g}${foot(-1,feet[0])}${foot(1,feet[1])}</g>${tube(19+sag,C)}${pa(`M-39 ${f(RY+5+sag*.4)}Q-29 ${f(RY+10+sag*.5)} -17 ${f(RY+11.5+sag*.6)}`,'none',min(2.6,T*.2),'#fff')}<g transform="${sq}">${front}${flip(-1,fl[0],fan)}${flip(1,fl[1])}</g>${over}</g></g>${bubble&&`<g transform="scale(${Z})">${bubble}</g>`}`;
}
