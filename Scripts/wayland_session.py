import os, json, subprocess as sp, time, sys, select
assert os.environ['RUNNER_ENVIRONMENT']=='github-hosted'
fixture=sp.Popen([sys.executable,'Scripts/wayland_fixture.py'],stdout=sp.PIPE,text=True)
time.sleep(2)
p=sp.Popen(['target/release/native-computer-use-mcp','--no-indicator'],env=dict(os.environ,NCU_PLATFORM_PYTHON=sys.executable),stdin=sp.PIPE,stdout=sp.PIPE,text=True)
def send(name,**args):
    print(json.dumps(dict(jsonrpc='2.0',id=1,method='tools/call',params=dict(name=name,arguments=args))),file=p.stdin,flush=True)
def read():
    assert select.select([p.stdout],[],[],15)[0],'No response'
    reply=json.loads(p.stdout.readline())['result']
    print(reply['content'][0]['text'][:180])
    assert not reply['isError']
    return reply['content']
import gi
gi.require_version('Atspi','2.0')
from gi.repository import Atspi
Atspi.init()
def nodes(obj,d=0):
    if d>32:return
    yield obj
    for i in range(min(30,obj.get_child_count())):
        yield from nodes(obj.get_child_at_index(i),d+1)
def actions(obj):
    iface=obj.get_action_iface()
    return [iface.get_action_name(i) for i in range(iface.get_n_actions())] if iface else []
def press(obj):
    a=actions(obj)
    print('press',obj.get_name(), a)
    assert obj.get_action_iface().do_action(a.index('click') if 'click' in a else 0)
    time.sleep(.7)
def state(obj,flag):
    return obj.get_state_set().contains(getattr(Atspi.StateType,flag))
send('desktop_status')
read()
send('desktop_status',request=True)
time.sleep(4)
root=Atspi.get_desktop(0)
app=next(root.get_child_at_index(i) for i in range(root.get_child_count()) if root.get_child_at_index(i).get_name()=='xdg-desktop-portal-gnome')
items=list(nodes(app))
assert any(o.get_name()=='Remote Desktop' for o in items)
toggle=next(o for o in items if o.get_role_name()=='check box' and o.get_name()=='Allow Remote Interaction')
if not state(toggle,'CHECKED'):
    press(toggle)
assert state(toggle,'CHECKED')
share=next(o for o in items if o.get_role_name()=='push button' and o.get_name()=='Share')
assert state(share,'SENSITIVE')
press(share)
time.sleep(2)
sp.run(['import','-window','root','/tmp/dialog.png'])
read()
import base64,io
from PIL import Image
time.sleep(2)
send('desktop_screen')
image=Image.open(io.BytesIO(base64.b64decode(read()[1]['data'])))
w,h=image.size
print('PipeWire capture',w,h)
def action(tool,**args):
    time.sleep(2)
    send(tool,**args)
    read()
def check(value, expected):
    send('desktop_screen')
    read()
    action('desktop_mouse',action='click',x=w//2,y=h//4)
    action('desktop_key',key='ctrl+a')
    action('desktop_type',text=value)
    action('desktop_key',key='backspace')
    action('desktop_mouse',action='click',x=w//2,y=h*3//4)
    assert select.select([fixture.stdout],[],[],5)[0]
    result=fixture.stdout.readline().strip()
    print('Input',value,'expected',expected,'actual',result)
    return result=='Clicked:'+expected

lower=check('wayland42','wayland4')
mixed=check('WayLand42','WayLand4')
p.stdin.close()
p.wait(timeout=5)
fixture.terminate()
assert lower, 'lowercase input failed'
assert mixed, 'uppercase input failed'
