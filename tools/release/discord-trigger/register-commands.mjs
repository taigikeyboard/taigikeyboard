// Creates or updates the trigger's commands in one Discord server.
//
// Usage: DISCORD_BOT_TOKEN=… node register-commands.mjs <server id>
// The token is the trigger application's own, needed only here.

const COMMANDS = [
  { name: 'release', description: 'Build the desktop release and stage its draft' },
  { name: 'publish', description: 'Publish the staged desktop draft' },
  { name: 'nightly', description: 'Build main and replace the nightly packages' },
];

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
for (const command of COMMANDS) {
  // "0": hidden from everyone but the server's administrators. The Worker checks the user itself.
  await discord('POST', `/applications/${id}/guilds/${serverId}/commands`, { ...command, default_member_permissions: '0' });
  console.log(`/${command.name} registered for ${name}`);
}
