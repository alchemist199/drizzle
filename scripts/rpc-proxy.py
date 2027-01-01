import subprocess, json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
UP="https://soroban-testnet.stellar.org"
class H(BaseHTTPRequestHandler):
    def do_POST(self):
        body=self.rfile.read(int(self.headers.get('Content-Length',0)))
        data=None; code=502
        for attempt in range(3):
            p=subprocess.run(['curl','-s','-m','60','-X','POST',UP,'-H','Content-Type: application/json','-H','User-Agent: stellar-cli','--data-binary','@-'],input=body,capture_output=True)
            if p.returncode==0 and p.stdout:
                data=p.stdout; code=200; break
            print('curl error',attempt,p.returncode,p.stderr[:200],flush=True)
        if data is None:
            data=json.dumps({"error":"upstream curl failed"}).encode()
        self.send_response(code); self.send_header('Content-Type','application/json'); self.send_header('Content-Length',str(len(data))); self.end_headers(); self.wfile.write(data)
    def log_message(self,*a): pass
ThreadingHTTPServer(('127.0.0.1',8791),H).serve_forever()
