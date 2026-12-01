import { Component } from '@angular/core';

@Component({
  selector: 'app-root',
  template: '<button (click)="go()" [disabled]="busy">{{ title }}</button>',
})
export class AppComponent {
  title = 'app';
  busy = false;
  go(): void {}
}
