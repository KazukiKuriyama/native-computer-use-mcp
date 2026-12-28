import os, json, subprocess as sp, time, sys, select, glob
assert os.environ['RUNNER_ENVIRONMENT']=='github-hosted'
fixture=sp.Popen([sys.executable,'legacy/Tests/gtk_fixture.py'])
time.sleep(2)
p=sp.Popen(['./'+glob.glob('*linux-gnu')[0],'--no-indicator'],env=dict(os.environ,NCU_PLATFORM_PYTHON=sys.executable),stdin=sp.PIPE,stdout=sp.PIPE,text=True)
def send(name,**args):
    print(json.dumps(dict(jsonrpc='2.0',id=1,method='tools/call',params=dict(name=name,arguments=args))),file=p.stdin,flush=True)
def read():
    assert select.select([p.stdout],[],[],15)[0],'No response'
    reply=json.loads(p.stdout.readline())['result']
    print(reply['content'][0]['text'][:180])
    assert not reply['isError']
    return reply['content']
def dump():
    import gi
    gi.require_version('Atspi','2.0')
    from gi.repository import Atspi
    Atspi.init()
    time.sleep(.8)
    def visit(obj,d):
        if d>12:return
        try:
            print(' '*d,obj.get_role_name(),obj.get_name()[:60])
            for i in range(min(16,obj.get_child_count())):visit(obj.get_child_at_index(i),d+1)
        except Exception:pass
    visit(Atspi.get_desktop(0),0)
send('desktop_status')
read()
send('desktop_status',request=True)
time.sleep(4)
dump()
read()
