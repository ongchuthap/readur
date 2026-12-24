import type {
  Around,
  Clusters,
  Connection,
  Evidence,
  FamilyTree,
  LinkGroup,
  LinkKind,
  Neighbour,
  NetworkLink,
  NetworkParty,
  NetworkRelation,
  Shared,
} from '../../../types/generated';

/** An invented family and whom they deal with. */
const NAMES = {
  khoi: 'Trần Minh Khôi',
  lan: 'Nguyễn Thị Lan',
  an: 'Trần Minh An',
  ha: 'Trần Thu Hà',
  binh: 'Trần Văn Bình',
  hoa: 'Lê Thị Hoa',
  mai: 'Trần Thị Mai',
  duc: 'Phạm Quốc Đức',
  tuan: 'Vũ Anh Tuấn',
  saomai: 'Công ty Cổ phần Giải pháp Sao Mai',
  bank: 'Ngân hàng Hồng Hà',
  school: 'Trường THCS Hoa Sen',
  clinic: 'Phòng khám Đa khoa Tâm An',
} as const;
export type Who = keyof typeof NAMES;

const ORGANIZATIONS: readonly Who[] = ['saomai', 'bank', 'school', 'clinic'];

export const party = (id: Who, tentative = false): NetworkParty => ({
  id,
  name: NAMES[id],
  kind: ORGANIZATIONS.includes(id) ? 'organization' : 'person',
  tentative,
});

export const shared = (papers = 0, photo_sessions = 0): Shared => ({
  papers,
  photo_sessions,
  last: papers + photo_sessions ? '2026-03-02' : null,
  strength: papers,
  recent: papers,
  sure: papers > 2,
});

const LABELS = {
  spouse: { vi: 'Vợ, chồng', en: 'Spouse' },
  child: { vi: 'Con', en: 'Child' },
  sibling: { vi: 'Anh chị em', en: 'Sibling' },
  father: { vi: 'Cha', en: 'Father' },
  mother: { vi: 'Mẹ', en: 'Mother' },
  aunt: { vi: 'Họ hàng', en: 'Relative' },
  job: { vi: 'Nơi làm việc', en: 'Workplace' },
  colleague: { vi: 'Đồng nghiệp', en: 'Colleague' },
};

export const relation = (what: keyof typeof LABELS, more: Partial<NetworkRelation> = {}): NetworkRelation => ({
  fact_id: `fact-${what}`,
  field: `rel.${what}`,
  label: LABELS[what],
  note: null,
  start: null,
  end: null,
  ended: false,
  kind: 'stated',
  ...more,
});

const near = (id: Who, group: LinkGroup, relations: NetworkRelation[], common: Shared, kind: LinkKind = relations[0]?.kind ?? 'together'): Neighbour => ({
  party: party(id, id === 'mai'),
  group,
  kind,
  relations,
  shared: common,
});

export const link = (a: Who, b: Who, relations: NetworkRelation[] = [], common = shared()): NetworkLink => ({
  a,
  b,
  kind: relations[0]?.kind ?? 'together',
  relations,
  shared: common,
});

const LINKS = [
  link('lan', 'an', [relation('child')], shared(2)),
  link('lan', 'ha', [relation('child')], shared(1)),
  link('an', 'ha', [relation('sibling')]),
  link('binh', 'hoa', [relation('spouse')]),
  link('an', 'school', [], shared(5)),
  link('ha', 'school', [], shared(3)),
  link('lan', 'bank', [], shared(2)),
  link('duc', 'saomai', [relation('job', { note: 'Giám đốc dự án', end: '2019', ended: true })], shared(1)),
  link('tuan', 'saomai', [], shared(2)),
  link('mai', 'binh', [relation('father', { kind: 'proposed' })], shared(1)),
  link('lan', 'clinic', [], shared(1)),
  link('an', 'clinic', [], shared(1)),
];

export const AROUND: Around = {
  center: party('khoi'),
  nodes: [
    near('lan', 'family', [relation('spouse', { start: '20/11/2009' })], shared(7, 2)),
    near('an', 'family', [relation('child')], shared(4, 2)),
    near('ha', 'family', [relation('child')], shared(2, 1)),
    near('binh', 'family', [relation('father')], shared(2)),
    near('hoa', 'family', [relation('mother')], shared(1)),
    near('mai', 'family', [relation('aunt', { kind: 'proposed' })], shared(1)),
    near('saomai', 'work', [relation('job', { note: 'Trưởng phòng kỹ thuật', start: '1/3/2015' })], shared(5)),
    near('duc', 'work', [relation('colleague', { end: '2019', ended: true })], shared(1)),
    near('bank', 'papers', [], shared(6)),
    near('school', 'papers', [], shared(4)),
    near('tuan', 'papers', [], shared(3)),
    near('clinic', 'papers', [], shared(3)),
  ],
  links: LINKS,
  total: { family: 6, work: 2, other: 0, papers: 11 },
  hidden: { person: 4, organization: 3 },
  once: 9,
  secret: 1,
};

const kin = (id: Who, born: string | null, died: string | null, female: boolean, more = 0) => ({ party: party(id, id === 'mai'), born, died, female, more });

export const FAMILY: FamilyTree = {
  center: 'khoi',
  rows: [
    { row: -1, people: [kin('hoa', '1954', null, true, 2), kin('binh', '1950', '2019', false, 1)] },
    { row: 0, people: [kin('lan', '14/2/1985', null, true), kin('khoi', '3/8/1982', null, false), kin('mai', '1979', null, true)] },
    { row: 1, people: [kin('ha', '6/9/2015', null, true), kin('an', '2/2/2011', null, false)] },
  ],
  couples: [
    { a: 'binh', b: 'hoa', kind: 'stated', ended: false },
    { a: 'khoi', b: 'lan', kind: 'stated', ended: false },
  ],
  parents: [
    { parents: ['binh', 'hoa'], child: 'khoi', kind: 'stated' },
    { parents: ['binh', 'hoa'], child: 'mai', kind: 'proposed' },
    { parents: ['khoi', 'lan'], child: 'an', kind: 'stated' },
    { parents: ['khoi', 'lan'], child: 'ha', kind: 'stated' },
  ],
};

export const EVIDENCE: Evidence = {
  a: party('khoi'),
  b: party('lan'),
  shared: shared(7, 2),
  facts: [
    {
      fact_id: 'fact-spouse',
      party: 'khoi',
      related: 'lan',
      field: 'rel.spouse',
      label: LABELS.spouse,
      note: null,
      start: '20/11/2009',
      end: null,
      kind: 'stated',
      origin: 'rule',
      document: { id: 'paper-1', name: 'Giấy chứng nhận kết hôn' },
      quote: 'Họ và tên vợ: Nguyễn Thị Lan',
      quote_start: 210,
      quote_end: 238,
    },
  ],
  documents: [
    { id: 'paper-2', name: 'Hợp đồng thuê nhà số 12', date: '2026-03-02', is_photo: false, a_roles: ['party_b'], b_roles: [] },
    { id: 'paper-3', name: 'Đà Nẵng 2025', date: '2025-07-14', is_photo: true, a_roles: [], b_roles: [] },
    { id: 'paper-1', name: 'Giấy chứng nhận kết hôn', date: '2009-11-20', is_photo: false, a_roles: [], b_roles: [] },
  ],
  document_total: 9,
  secret: 0,
};

const step = (id: Who, by: NetworkLink | null = null) => ({ party: party(id, id === 'mai'), link: by });

export const CONNECTION: Connection = {
  ways: [
    {
      steps: [
        step('duc'),
        step('saomai', link('duc', 'saomai', [relation('job', { note: 'Giám đốc dự án', end: '2019', ended: true })], shared(1))),
        step('lan', link('saomai', 'lan', [relation('colleague', { note: 'Kế toán', start: '2012', end: '2016', ended: true })])),
      ],
    },
    { steps: [step('duc'), step('bank', link('duc', 'bank', [], shared(2))), step('lan', link('bank', 'lan', [], shared(2)))] },
  ],
  max_steps: 4,
  left_out: [{ party: party('khoi'), why: 'myself' }],
};

export const EVERYBODY_FEW: Clusters = {
  clusters: [],
  links: [],
  small_clusters: 0,
  small_size: 0,
  alone: 3,
  nodes: AROUND.nodes.map((n) => n.party),
  node_links: LINKS,
  hidden: 0,
  left_out: [{ party: party('khoi'), why: 'myself' }],
};

const cluster = (top: Who[], size: number, documents: number) => ({ id: top[0], top: top.map((id) => party(id)), size, documents });

export const GROUPED: Clusters = {
  clusters: [
    cluster(['lan', 'an', 'ha'], 16, 74),
    cluster(['saomai', 'duc', 'tuan'], 22, 61),
    cluster(['binh', 'hoa'], 9, 18),
    cluster(['bank'], 6, 33),
    cluster(['school', 'clinic'], 2, 12),
  ],
  links: [
    { a: 'lan', b: 'binh', links: 7 },
    { a: 'lan', b: 'school', links: 3 },
    { a: 'saomai', b: 'bank', links: 1 },
  ],
  small_clusters: 4,
  small_size: 11,
  alone: 37,
  nodes: [],
  node_links: [],
  hidden: 0,
  left_out: [{ party: party('khoi'), why: 'myself' }],
};
