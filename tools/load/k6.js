// Load test of one route. Usage: k6 run -e BASE=http://127.0.0.1:4001 -e ROUTE=reverse -e URLS=urls.json tools/load/k6.js
import http from 'k6/http';
import { check } from 'k6';

const urls = JSON.parse(open(__ENV.URLS))[__ENV.ROUTE];

export const options = {
  vus: Number(__ENV.VUS || 16),
  duration: __ENV.DURATION || '30s',
  summaryTrendStats: ['avg', 'p(50)', 'p(95)', 'p(99)', 'max'],
};

export default function () {
  const res = http.get(__ENV.BASE + urls[Math.floor(Math.random() * urls.length)]);
  check(res, { 'status 200': (r) => r.status === 200 });
}
