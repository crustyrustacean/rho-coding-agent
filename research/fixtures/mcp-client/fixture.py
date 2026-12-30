"""Exercise the standalone probe without contacting a real MCP service."""
import json
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer


SEARCH = {
    'name': 'web_search',
    'description': 'Return an offline citation.',
    'inputSchema': {
        'type': 'object',
        'properties': {
            'objective': {'type': 'string'},
            'search_queries': {'type': 'array', 'items': {'type': 'string'}, 'minItems': 1},
        },
        'required': ['objective', 'search_queries'],
    },
}
OTHER = dict(SEARCH, name='not_allowed')


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        if self.path != '/mcp?tools=web_search':
            return self.send_error(404)
        msg = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        method = msg['method']
        self.server.calls.append(method)
        case = self.server.case
        if method == 'initialize':
            result = {'protocolVersion': msg['params']['protocolVersion'],
                      'capabilities': {'tools': {}},
                      'serverInfo': {'name': 'fixture', 'version': '1'}}
        elif method == 'notifications/initialized':
            self.send_response(202)
            self.end_headers()
            return
        elif method == 'tools/list':
            result = {'tools': [OTHER, SEARCH]}
            if case == 'duplicate':
                result['tools'].append(SEARCH)
            if case == 'missing':
                result['tools'] = [OTHER]
            if case == 'partial':
                result['nextCursor'] = 'more'
        elif method == 'tools/call':
            self.server.params = msg['params']
            result = {'content': [{'type': 'text', 'text': 'https://example.invalid/source'}],
                      'isError': case == 'error'}
        else:
            return self.send_error(400)
        data = json.dumps({'jsonrpc': '2.0', 'id': msg['id'], 'result': result}).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def test(binary, case):
    with HTTPServer(('127.0.0.1', 0), Handler) as server:
        server.case = case
        server.calls = []
        worker = threading.Thread(target=server.serve_forever, args=(0.02,))
        worker.start()
        try:
            proc = subprocess.run([binary, str(server.server_port)], timeout=12,
                                  text=True, capture_output=True)
        finally:
            server.shutdown()
            worker.join()
        expected = ['initialize', 'notifications/initialized', 'tools/list']
        if case in ('ok', 'error'):
            expected.append('tools/call')
        if server.calls != expected or (proc.returncode == 0) != (case == 'ok'):
            raise RuntimeError((case, server.calls, proc.returncode, proc.stderr))
        reason = {
            'missing': 'missing search tool',
            'duplicate': 'ambiguous or incomplete discovery',
            'partial': 'ambiguous or incomplete discovery',
            'error': 'expected a successful fixture citation',
        }.get(case)
        if reason and (proc.returncode != 1 or reason not in proc.stderr):
            raise RuntimeError((case, proc.returncode, proc.stderr))
        if 'tools/call' in expected:
            if server.params['name'] != 'web_search' or server.params['arguments'] != {
                'objective': 'Find the fixture document',
                'search_queries': ['offline fixture document'],
            }:
                raise RuntimeError(server.params)
        print('PASS', case, proc.stdout.strip())


if __name__ == '__main__':
    for scenario in ('ok', 'missing', 'duplicate', 'partial', 'error'):
        test(sys.argv[1], scenario)
