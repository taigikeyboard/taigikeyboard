// Starts the desktop release workflows from Discord: `/release train` and `/release publish`,
// accepted only from one user in one channel. Setup: docs/architecture/desktop-release.md
// § One-time: the Discord trigger.
//
// Secrets (`wrangler secret put`), the ids among them because they identify a person:
// DISCORD_PUBLIC_KEY, ALLOWED_CHANNEL_ID, ALLOWED_USER_ID, GITHUB_TOKEN.
// Starting a run is all the token can do for a release: each job that signs or
// publishes still waits for the `release` environment's reviewer.

const REPOSITORY = 'taigikeyboard/taigikeyboard';
const MAX_CLOCK_SKEW_SECONDS = 300;

const PING = 1;
const APPLICATION_COMMAND = 2;
const PONG = 1;
const MESSAGE = 4;
const DEFERRED_MESSAGE = 5;
const EPHEMERAL = 64;

// `/release <action>` → the workflow it starts on `main` and that workflow's inputs.
const WORKFLOWS = {
  train: {
    file: 'desktop-train.yml',
    // A complete draft is replaced only on request: a repeated command must not delete it.
    inputs: (options) => ({ restage: String(options.restage === true) }),
  },
  publish: { file: 'desktop-publish.yml', inputs: () => ({}) },
};

function hexBytes(hex) {
  if (!/^([0-9a-f]{2})+$/i.test(hex ?? '')) return null;
  return Uint8Array.from(hex.match(/../g), (byte) => Number.parseInt(byte, 16));
}

// Discord signs timestamp + raw body with the application's Ed25519 key. The
// timestamp check keeps a captured request from being sent again later.
async function isFromDiscord(request, body, publicKey) {
  const timestamp = request.headers.get('X-Signature-Timestamp') ?? '';
  const signature = hexBytes(request.headers.get('X-Signature-Ed25519'));
  if (signature?.length !== 64 || !/^\d+$/.test(timestamp)) return false;
  if (Math.abs(Date.now() / 1000 - Number(timestamp)) > MAX_CLOCK_SKEW_SECONDS) return false;
  const key = await crypto.subtle.importKey('raw', hexBytes(publicKey), 'Ed25519', false, ['verify']);
  return crypto.subtle.verify('Ed25519', key, signature, new TextEncoder().encode(timestamp + body));
}

// → the sentence the command's reply ends up showing.
async function startWorkflow(action, options, token) {
  const { file, inputs } = WORKFLOWS[action];
  const response = await fetch(`https://api.github.com/repos/${REPOSITORY}/actions/workflows/${file}/dispatches`, {
    method: 'POST',
    headers: {
      Accept: 'application/vnd.github+json',
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
      'User-Agent': 'taigikeyboard-release-trigger',
      // The first version whose answer names the run it started.
      'X-GitHub-Api-Version': '2026-03-10',
    },
    body: JSON.stringify({ ref: 'main', inputs: inputs(options) }),
  });
  if (!response.ok) return `GitHub refused to start ${file}: HTTP ${response.status}`;
  const run = await response.json();
  return `Started ${file}. It ends on its own, with the reason in its summary, when there is nothing to do: ${run.html_url}`;
}

async function runAction(interaction, action, options, env) {
  let content;
  try {
    content = await startWorkflow(action, options, env.GITHUB_TOKEN);
  } catch (error) {
    console.error(error);
    content = `No answer from GitHub for /release ${action}. Check the Actions page before trying again.`;
  }
  const reply = await fetch(
    `https://discord.com/api/v10/webhooks/${interaction.application_id}/${interaction.token}/messages/@original`,
    {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ content, allowed_mentions: { parse: [] } }),
    },
  );
  if (!reply.ok) console.error(`Discord refused the reply: HTTP ${reply.status}; it was: ${content}`);
}

export default {
  async fetch(request, env, ctx) {
    if (request.method !== 'POST') return new Response(null, { status: 405 });
    const body = await request.text();
    if (!(await isFromDiscord(request, body, env.DISCORD_PUBLIC_KEY))) return new Response(null, { status: 401 });

    const interaction = JSON.parse(body);
    if (interaction.type === PING) return Response.json({ type: PONG });

    // A subcommand arrives as the command's one option, holding its own options.
    const [subcommand] = interaction.data?.options ?? [];
    const action = subcommand?.name;
    const isAllowed =
      interaction.type === APPLICATION_COMMAND &&
      interaction.data.name === 'release' &&
      Object.hasOwn(WORKFLOWS, action ?? '') &&
      Boolean(env.ALLOWED_CHANNEL_ID && env.ALLOWED_USER_ID) &&
      interaction.channel_id === env.ALLOWED_CHANNEL_ID &&
      interaction.member?.user?.id === env.ALLOWED_USER_ID;
    if (!isAllowed) return Response.json({ type: MESSAGE, data: { content: 'Not available here.', flags: EPHEMERAL } });

    const options = Object.fromEntries((subcommand.options ?? []).map(({ name, value }) => [name, value]));
    // Discord allows 3 seconds for the first answer; the run link follows in an edit.
    ctx.waitUntil(runAction(interaction, action, options, env));
    return Response.json({ type: DEFERRED_MESSAGE });
  },
};
