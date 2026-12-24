import { describe, expect, it } from 'vitest';
import { aroundHref, readAddress, writeAddress } from '../address';

describe('the address of the relations page', () => {
  it('shows everybody unless it says whom to look around', () => {
    expect(readAddress('').view).toBe('overview');
    expect(readAddress('?around=p-1').view).toBe('around');
    expect(readAddress('?paper=d-1').view).toBe('around');
    expect(readAddress('?around=p-1&view=family').view).toBe('family');
  });

  it('reads back what it writes and leaves out what goes without saying', () => {
    const search = '?around=p-1&only=family,papers&at=2015&suggested=0&as=list&pick=p-2&with=p-3';
    const address = readAddress(search);
    expect(address).toMatchObject({ who: 'p-1', only: ['family', 'papers'], year: 2015, suggested: false, as: 'list', pick: 'p-2', with: 'p-3' });
    expect(readAddress(writeAddress(address))).toEqual(address);
    expect(writeAddress(readAddress(''))).toBe('');
  });

  it('ignores what makes no sense', () => {
    expect(readAddress('?view=nonsense&at=soon&only=x,work&as=film')).toMatchObject({ view: 'overview', year: null, only: ['work'], as: null });
  });

  it('keeps the parameters of others, such as an open drawer', () => {
    expect(writeAddress({ ...readAddress(''), view: 'around', who: 'p-1' }, '?party=p-9&around=p-0')).toBe('?party=p-9&around=p-1');
  });

  it('links to the diagram around a record or a document', () => {
    expect(aroundHref({ party: 'p-1' })).toBe('/relations?around=p-1');
    expect(aroundHref({ document: 'd-1' })).toBe('/relations?paper=d-1');
  });
});
