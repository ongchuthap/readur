import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { Avatar } from './Avatar';

describe('Avatar', () => {
  it('shows two initials and names the person', () => {
    render(<Avatar name="Alex Lindqvist" />);
    expect(screen.getByRole('img', { name: 'Alex Lindqvist' })).toHaveTextContent('AL');
  });
  it('uses the first two letters for a single name', () => {
    render(<Avatar name="alex" />);
    expect(screen.getByRole('img', { name: 'alex' })).toHaveTextContent('AL');
  });
  it.each([
    ['Công ty Cổ phần Công nghệ Sao Mai', 'CM'],
    ['Công ty TNHH MTV Bảo hiểm An Tâm', 'BT'],
    ['Bệnh viện Bình Minh', 'BM'],
    ['Acme Trading Co., Ltd.', 'AT'],
    ['Company', 'CO'],
  ])('tells companies apart by their own name: %s', (name, letters) => {
    render(<Avatar name={name} kind="organization" />);
    expect(screen.getByRole('img', { name })).toHaveTextContent(letters);
  });
});
