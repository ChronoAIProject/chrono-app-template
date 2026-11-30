import config from '../../app.config.json' with { type: 'json' };
import { createApi } from './app.mjs';

const port = Number(process.env.PORT ?? 3001);
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  throw new Error('PORT must be an integer from 1 to 65535');
}

createApi(config, process.env).listen(port, '0.0.0.0', () => {
  console.log('Chrono API listening on port ' + port);
});
