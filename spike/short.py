import json,sys
for f in sys.argv[1:]:
  d=json.load(open(f)); m=d.get('memory') or {}
  for r in (d['result'] if isinstance(d['result'],list) else [d['result']]):
    print(f.split('/')[-1], 's/min=%.1f'%r['secondsPerMinute'] if 'secondsPerMinute' in r else '', {k:round(v/1000,1) for k,v in r.get('wait',{}).items()}, r.get('encoded'), r.get('error'), r.get('bytes'), 'web',m.get('webPeakMB'),'gpu',m.get('gpuPeakMB'),'cpu',m.get('webCPUs'),m.get('gpuCPUs'))
