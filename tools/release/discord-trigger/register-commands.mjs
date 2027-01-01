// Creates or updates `/release` in one Discord server.
//
// Usage: DISCORD_BOT_TOKEN=… node register-commands.mjs <server id>
// The token is the trigger application's own, needed only here.

const SUBCOMMAND = 1;
const BOOLEAN = 5;
const COMMAND = {
  name: 'release',
  description: 'Desktop release',
  // Hidden from everyone but the server's administrators. The Worker checks the user itself.
  default_member_permissions: '0',
  options: [
    {
      name: 'train',
      description: 'Cut the desktop release and stage its draft',
      type: SUBCOMMAND,
      options: [{ name: 'restage', description: 'Replace the draft even when it is already complete', type: BOOLEAN }],
    },
    { name: 'publish', description: 'Publish the staged desktop draft', type: SUBCOMMAND },
  ],
};

const [serverId] = process.argv.slice(2);
const token = process.env.DISCORD_BOT_TOKEN;
if (!/^\d+$/.test(serverId ?? '') || !token) {
  console.error('usage: DISCORD_BOT_TOKEN=… node register-commands.mjs <server id>');
  process.exit(2);
}

async function discord(method, path, body) {
  const response = await fetch(`https://discord.com/api/v10${path}`, {
    method,
    headers: { Authorization: `Bot ${token}`, 'Content-Type': 'application/json' },
    body: body && JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`Discord ${method} ${path}: HTTP ${response.status} ${await response.text()}`);
  return response.json();
}

const { id, name } = await discord('GET', '/applications/@me');
await discord('POST', `/applications/${id}/guilds/${serverId}/commands`, COMMAND);
console.log(`/${COMMAND.name} registered for ${name}`);
