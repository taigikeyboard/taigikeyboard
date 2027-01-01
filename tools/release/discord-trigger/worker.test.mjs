import assert from 'node:assert/strict';
import { afterEach, beforeEach, test } from 'node:test';

import worker from './worker.mjs';

const CHANNEL = '100';
const USER = '200';
const RUN_URL = 'https://github.com/taigikeyboard/taigikeyboard/actions/runs/1';

const keys = await crypto.subtle.generateKey('Ed25519', true, ['sign', 'verify']);
const hex = (buffer) => Buffer.from(buffer).toString('hex');
const env = {
  DISCORD_PUBLIC_KEY: hex(await crypto.subtle.exportKey('raw', keys.publicKey)),
  ALLOWED_CHANNEL_ID: CHANNEL,
  ALLOWED_USER_ID: USER,
  GITHUB_TOKEN: 'token',
};

const realFetch = globalThis.fetch;
let calls;
let github;

beforeEach(() => {
  calls = [];
  github = () => Response.json({ html_url: RUN_URL });
  globalThis.fetch = async (url, init) => {
    calls.push({ url, ...init, body: JSON.parse(init.body) });
    return url.startsWith('https://api.github.com/') ? github() : Response.json({});
  };
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

const release = (action, overrides = {}, options = undefined) => ({
  type: 2,
  application_id: '300',
  token: 'reply-token',
  channel_id: CHANNEL,
  member: { user: { id: USER } },
  data: { name: 'release', options: [{ name: action, type: 1, options }] },
  ...overrides,
});

async function send(interaction, { age = 0, tamper = false, environment = env } = {}) {
  const body = JSON.stringify(interaction);
  const timestamp = String(Math.floor(Date.now() / 1000) - age);
  const signature = hex(await crypto.subtle.sign('Ed25519', keys.privateKey, Buffer.from(timestamp + body)));
  const pending = [];
  const response = await worker.fetch(
    new Request('https://trigger.example/', {
      method: 'POST',
      headers: { 'X-Signature-Ed25519': signature, 'X-Signature-Timestamp': timestamp },
      body: tamper ? `${body} ` : body,
    }),
    environment,
    { waitUntil: (promise) => pending.push(promise) },
  );
  await Promise.all(pending);
  return response;
}

test('answers Discord’s ping', async () => {
  assert.deepEqual(await (await send({ type: 1 })).json(), { type: 1 });
});

test('/release train starts the train on main without replacing a complete draft, and replies with the run', async () => {
  const response = await send(release('train'));
  assert.deepEqual(await response.json(), { type: 5 });
  const [dispatch, reply] = calls;
  assert.match(dispatch.url, /\/repos\/taigikeyboard\/taigikeyboard\/actions\/workflows\/desktop-train\.yml\/dispatches$/);
  assert.deepEqual(dispatch.body, { ref: 'main', inputs: { restage: 'false' } });
  // Older versions answer without the run.
  assert.equal(dispatch.headers['X-GitHub-Api-Version'], '2026-03-10');
  assert.match(reply.url, /\/webhooks\/300\/reply-token\/messages\/@original$/);
  assert.match(reply.body.content, new RegExp(RUN_URL));
});

test('/release train restage:True asks for the draft to be replaced', async () => {
  await send(release('train', {}, [{ name: 'restage', type: 5, value: true }]));
  assert.deepEqual(calls[0].body.inputs, { restage: 'true' });
});

test('/release publish starts the publish workflow', async () => {
  await send(release('publish'));
  assert.match(calls[0].url, /desktop-publish\.yml\/dispatches$/);
  assert.deepEqual(calls[0].body, { ref: 'main', inputs: {} });
});

test('says so when GitHub refuses, and when it cannot be reached', async () => {
  github = () => new Response('{}', { status: 401 });
  await send(release('train'));
  assert.match(calls[1].body.content, /refused.*401/);

  calls = [];
  github = () => {
    throw new TypeError('network');
  };
  await send(release('train'));
  assert.match(calls[1].body.content, /Check the Actions page/);
});

test('starts nothing for another user, channel, command or a direct message', async () => {
  for (const interaction of [
    release('train', { member: { user: { id: '999' } } }),
    release('train', { channel_id: '999' }),
    release('train', { member: undefined, user: { id: USER } }),
    release('toString'),
    release('train', { data: { name: 'release' } }),
    release('train', { data: { name: 'other', options: [{ name: 'train', type: 1 }] } }),
    release('train', { type: 3 }),
  ]) {
    const response = await send(interaction);
    assert.equal((await response.json()).data.flags, 64);
  }
  assert.equal((await (await send(release('train', { channel_id: undefined }), { environment: { ...env, ALLOWED_CHANNEL_ID: undefined } })).json()).type, 4);
  assert.deepEqual(calls, []);
});

test('rejects a tampered, old or unsigned request', async () => {
  assert.equal((await send(release('train'), { tamper: true })).status, 401);
  assert.equal((await send(release('train'), { age: 600 })).status, 401);
  const unsigned = new Request('https://trigger.example/', { method: 'POST', body: '{"type":1}' });
  assert.equal((await worker.fetch(unsigned, env, {})).status, 401);
  assert.equal((await worker.fetch(new Request('https://trigger.example/'), env, {})).status, 405);
  assert.deepEqual(calls, []);
});
