#!/bin/bash
# touch.sh W H STEPS [X1,Y1,X2,Y2 ...]: a virtual touch screen of W x H; each finger goes from X1,Y1 to X2,Y2 in STEPS steps of 8 ms
A="adb -s ${SERIAL:-emulator-5586}"; F=$(mktemp); python3 -I - "$@" > $F <<'P'
import json,sys
w,h,n=map(int,sys.argv[1:4]); fingers=[tuple(map(float,a.split(','))) for a in sys.argv[4:]]
o=[{"id":1,"command":"register","name":"Test Screen","vid":0x1234,"pid":0x101,"bus":"usb","configuration":[{"type":100,"data":[1,3]},{"type":101,"data":[330]},{"type":103,"data":[47,53,54,57]},{"type":110,"data":[1]}],
"abs_info":[{"code":c,"info":{"value":0,"minimum":0,"maximum":m,"fuzz":0,"flat":0,"resolution":0}} for c,m in((47,9),(53,w-1),(54,h-1),(57,65535))]}]
def inj(*e): o.append({"id":1,"command":"inject","events":[int(x) for t in e for x in t]+[0,0,0]})
def d(ms): o.append({"id":1,"command":"delay","duration":ms})
d(1500)
inj(*[e for i,f in enumerate(fingers) for e in((3,47,i),(3,57,i+1),(3,53,f[0]),(3,54,f[1]))],(1,330,1)); d(24)
for s in range(1,n+1): inj(*[e for i,f in enumerate(fingers) for e in((3,47,i),(3,53,f[0]+(f[2]-f[0])*s/n),(3,54,f[1]+(f[3]-f[1])*s/n))]); d(8)
inj(*[e for i in range(len(fingers)) for e in((3,47,i),(3,57,-1))],(1,330,0)); d(700)
print('\n'.join(map(json.dumps,o)))
P
$A push $F /data/local/tmp/touch.json >/dev/null; rm $F; $A shell "uinput /data/local/tmp/touch.json; rm /data/local/tmp/touch.json"
