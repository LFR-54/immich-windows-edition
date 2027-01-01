// Offline checks for optional and dynamic paths after packaging.
// Run with --import ./windows/preload.mjs in the assembled server directory.
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { mkdtemp, rm, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const load = name => import(pathToFileURL(resolve(name + '.mjs')));
const repo = name => load('app/dist/repositories/'+name+'.repository');
process.env.NODE_ENV = process.env.IMMICH_ENV = 'production';
process.env.IMMICH_HOST = '127.0.0.1';
const logger = { setContext(){}, error(...messages){console.error(...messages);} };
const root = await mkdtemp(join(tmpdir(),'vitrine-check-'));
try {
  const { EmailRepository } = await repo('email');
  const data = {displayName:'Test',baseUrl:'https://example.invalid/',username:'Test',password:'OfflineTest',
    albumId:'test',senderName:'Test',recipientName:'Test',albumName:'Album hors ligne',cid:'thumb'};
  for (const template of ['test','welcome','album-invite','album-update']) {
    const { html, text } = await new EmailRepository(logger).renderEmail({template,data,customTemplate:''});
    assert.ok(/<html/i.test(html) && html.length > 800 && text.length > 10);
    console.log('Email rendered offline', template, html.length, text.length);
  }
  const { OAuthRepository } = await repo('oauth');
  let issuer, discoveries = 0;
  const oidc = createServer((request, response) => {
    if (request.url !== '/.well-known/openid-configuration') {response.writeHead(404).end();return;}
    discoveries++;
    response.writeHead(200, {'Content-Type':'application/json'}).end(JSON.stringify({
      issuer, authorization_endpoint: issuer+'/authorize', token_endpoint: issuer+'/token',
      jwks_uri: issuer+'/keys', code_challenge_methods_supported:['S256'],
    }));
  });
  oidc.listen(0,'127.0.0.1');
  try {
    await once(oidc,'listening');
    issuer = 'http://127.0.0.1:' + oidc.address().port;
    const oauth = new OAuthRepository(logger);
    const {url, codeVerifier} = await oauth.authorize({issuerUrl:issuer,clientId:'test',clientSecret:'',
      allowInsecureRequests:true, scope:'openid',timeout:5},issuer+'/callback','test-state');
    const auth = new URL(url);
    assert.equal(discoveries,1);
    assert.equal(auth.origin,issuer);
    assert.equal(auth.searchParams.get('state'),'test-state');
    assert.equal(auth.searchParams.get('code_challenge_method'),'S256');
    assert.ok(codeVerifier);
    console.log('OAuth discovery and authorization URL with PKCE on loopback');
  } finally { oidc.close(); oidc.closeAllConnections(); }
  const { getSwaggerAssetsAbsoluteFSPath } = await load('app/swagger');
  const swagger = getSwaggerAssetsAbsoluteFSPath();
  assert.ok((await readFile(join(swagger, 'swagger-ui-bundle.js'))).length > 10000);
  console.log('Swagger asset found');
} finally {
  await rm(root,{recursive:true,force:true});
}
