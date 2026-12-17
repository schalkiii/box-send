import concurrent.futures as cf
import json
import os
import re
import time
from html.parser import HTMLParser
from pathlib import Path

import requests

base_dir = Path(os.environ["LOCALAPPDATA"]) / "BoxSend"
cfg_path = base_dir / "boxsend.json"
cookie_path = base_dir / "cookies.json"
with cfg_path.open(encoding="utf-8") as f:
    cfg = json.load(f)
with cookie_path.open(encoding="utf-8") as f:
    cookies = json.load(f)
ids = set(
    "audiences baozi cangbao dragonhd hdfans hdtime hdvideo kufei lajidui lemonhd longpt luckpt ptba ptcafe ptfans pthome ptlgs ptsbao ptzone qingwa sbpt shuioudao tangpt xdy city13 crabpt cspt cyanbug dubhe hdbao itzmx nanyang novahd oshen qilin railgun tey tjupt ubits xingyunge agsvpt panda iloli muxuege fenghuang gtk xingtan haoxue".split()  # noqa: SIM905
)
sites=[s for s in cfg['sourceSites'] if s['id'] in ids]
UA='Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36'


def _clean(parts):
    return ' '.join(' '.join(parts).split())


class _MessagePageParser(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.title_parts = []
        self.title_done = False
        self.in_title = False
        self.rows = []
        self.anchor = None
        self.anchors = []

    def handle_starttag(self, tag, attrs):
        if tag == 'title' and not self.title_done:
            self.in_title = True
        elif tag == 'tr':
            self.rows.append([])
        elif tag == 'a':
            href = dict(attrs).get('href') or ''
            self.anchor = {
                'href': href,
                'parts': [],
                'row': self.rows[-1] if self.rows else None,
                'viewmessage': 'viewmessage' in href,
            }

    def handle_data(self, data):
        if self.in_title:
            self.title_parts.append(data)
        if self.rows:
            self.rows[-1].append(data)
        if self.anchor is not None:
            self.anchor['parts'].append(data)

    def handle_endtag(self, tag):
        if tag == 'title' and self.in_title:
            self.in_title = False
            self.title_done = True
        elif tag == 'tr':
            if self.rows:
                self.rows.pop()
        elif tag == 'a' and self.anchor is not None:
            anchor = self.anchor
            self.anchor = None
            if anchor['viewmessage'] and len(self.anchors) < 20:
                text = _clean(anchor['parts'])
                row = _clean(anchor['row']) if anchor['row'] is not None else text
                self.anchors.append({
                    't': text,
                    'h': anchor['href'],
                    'row': row[:280],
                })

    @property
    def title(self):
        return ''.join(part.strip() for part in self.title_parts)

    @property
    def links(self):
        links = self.anchors[:20]
        self.anchors = []
        return links


def get(site):
    base=site['url'].rstrip('/')+'/'
    host=re.sub(r'https?://','',base).split('/')[0]
    s=requests.Session(); s.trust_env=False
    # prefer exact host key, then parent domain keys
    keys=[k for k in cookies if host==k or host.endswith('.'+k.lstrip('.')) or k.lstrip('.')==host]
    for k in keys:
        for c in cookies[k]:
            s.cookies.set(c['name'],c['value'])
    url=base+'messages.php'
    try:
        r=s.get(url,timeout=35,headers={'User-Agent':UA,'Accept-Language':'zh-CN,zh;q=0.9'},allow_redirects=True)
        parser=_MessagePageParser()
        parser.feed(r.text)
        parser.close()
        title=parser.title
        return {'site':site['id'],'host':host,'status':r.status_code,'final':r.url,'len':len(r.text),'title':title,'login':('login' in r.url.lower() or '登录' in title),'links':parser.links}
    except Exception as e:  # noqa: BLE001 - 单站失败不能中断整轮扫描
        return {'site':site['id'],'host':host,'status':None,'error':str(e)[:200],'links':[]}

out=[]
with cf.ThreadPoolExecutor(max_workers=8) as ex:
    for r in ex.map(get,sites):
        out.append(r)
        print(r['site'],r.get('status'),len(r.get('links',[])),r.get('title','')[:40],flush=True)
out_dir = base_dir / "evidence"
out_dir.mkdir(parents=True, exist_ok=True)
p = out_dir / f"site-message-scan3-{time.strftime('%Y%m%d')}.json"
with p.open("w", encoding="utf-8") as f:
    json.dump(out, f, ensure_ascii=False, indent=1)
print('WROTE', p)
