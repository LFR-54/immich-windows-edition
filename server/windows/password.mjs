// Private stdin of the supervised API. Neither the command nor the value returned
// by CliService may be logged: the latter also contains the cleartext password.
import { emit } from './events.mjs';

export async function resetPassword(app, { password, disconnect }) {
  const reply = data => emit('password', data);
  if (typeof password !== 'string' || password.length < 8) return reply({ error: 'invalid' });
  try {
    const { CliService } = await import('../app/dist/services/cli.service.js');
    const cli = app.get(CliService);
    const { admin } = await cli.resetAdminPassword(async () => ({
      newPassword: password, invalidateSessions: disconnect === true,
    }));
    const enabled = async () => (await cli.getConfig({ withCache: false })).passwordLogin.enabled === true;
    if (!await enabled()) await cli.enablePasswordLogin();
    // A file or environment setting can override the database after an update.
    return reply({ email: admin.email, login: await enabled() });
  } catch (error) {
    return reply({ error: error?.message === 'Admin account does not exist' ? 'no-admin' : 'failed' });
  }
}
