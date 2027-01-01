// Chargeur Windows de @immich/walkrs 0.0.17 : même API que lib/index.js du paquet d'origine.
import { createRequire } from 'node:module';

const native = createRequire(import.meta.url)('./walkrs.node');
export const { Matcher } = native;

export async function* walk(options) {
  for await (const batch of native.walk(options)) {
    yield JSON.parse(batch.toString());
  }
}

export function walkOrdered(options) {
  const batches = native.walkOrdered(options)[Symbol.asyncIterator]();
  return {
    async next() {
      const { done, value } = await batches.next();
      return done ? { done, value: undefined } : { done, value: JSON.parse(value.toString()) };
    },
    return: (value) => batches.return(value),
    throw: (error) => batches.throw(error),
    [Symbol.asyncIterator]() {
      return this;
    },
  };
}
